//! Declaration checks that apply even when a constant call skips a statement.

use std::collections::{BTreeMap, HashMap};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind::*, SyntaxNode};

use crate::body_rules::{self, Body, Refusal, Refusals, Rule, Timing};
use crate::typing::const_fn::case_matches::predicate_terms;
use crate::typing::const_fn::concat_target::{concat_target_operands, NO_VARIABLE};
use crate::typing::data_type::DataType;
use crate::typing::declaration::{
    declares_enum, enum_member_names, name_range, TYPE_OPERATOR_RANGE,
};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::evaluator::SkippedReads;
use crate::typing::methods::{dotted_method_name, writing_method, ArrayMethod, EnumMethod};
use crate::typing::pattern_target::PatternTarget;
use crate::typing::reductions::{children_in_scope, iterator_expression, IteratorClause};
use crate::typing::scope::{
    identifier_key, qualified, Binding, ConstantName, FunctionScope, Resolver,
};

pub(super) enum BodyError {
    Invalid(TextRange, String),
    VariableRead(TextRange, String),
    /// A name the function declares twice in one scope, at its later
    /// declaration. An elaborator that declares the scope itself reports
    /// the name as well.
    DeclaredTwice(TextRange, String),
    UndeterminedRead(TextRange, String),
    /// Independent errors collected by a body walk or a nested evaluation.
    Reported(Box<Diagnostics>),
}

impl BodyError {
    pub(super) fn range(&self) -> TextRange {
        match self {
            Self::Invalid(range, _)
            | Self::DeclaredTwice(range, _)
            | Self::VariableRead(range, _)
            | Self::UndeterminedRead(range, _) => *range,
            Self::Reported(diagnostics) => {
                let errors = diagnostics.all();
                errors
                    .iter()
                    .find(|error| !diagnostics.is_undetermined_read(error))
                    .unwrap_or(&errors[0])
                    .range
            }
        }
    }

    pub(super) fn report(self, diagnostics: &mut Diagnostics) {
        match self {
            Self::Invalid(range, message) => diagnostics.error(range, message),
            Self::DeclaredTwice(range, message) => diagnostics.declared_twice_error(range, message),
            Self::VariableRead(range, message) => diagnostics.runtime_value_error(range, message),
            Self::UndeterminedRead(range, message) => diagnostics.undetermined_read(range, message),
            Self::Reported(other) => diagnostics.extend(*other),
        }
    }
}

impl From<(TextRange, String)> for BodyError {
    fn from((range, message): (TextRange, String)) -> Self {
        Self::Invalid(range, message)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Local {
    Variable,
    ConstVariable,
    ConstantOrType,
    Typedef,
    /// A forward typedef, which a later declaration of the same name
    /// defines rather than declares twice.
    ForwardType,
    FunctionResult,
    /// A block, with the range of the block and that of its name: a name
    /// the scope declares beside it is reported at the name of the block.
    Block {
        block: TextRange,
        label: TextRange,
    },
    /// A formal, with the range of its name: it is entered before the body
    /// whatever its place in it. Signature typing checks whether a body
    /// variable can complete it.
    Port(TextRange),
}

use super::case_matches::{Term, Written as Pattern};

enum Visit {
    Node(SyntaxNode, Access),
    MatchArm(ast::CaseItem, Access),
    /// One term of the condition of a conditional statement that holds a
    /// `matches`.
    PredicateTerm(super::case_matches::Term, Access),
    Declare(String, Local, TextRange),
    /// An enum member and the declarations in its scope before the enum.
    DeclareMember(ast::EnumName, std::ops::Range<usize>),
    LeaveScope(usize),
}

/// Declares the variables of a pattern and reads its constants.
fn visit_pattern(pattern: Pattern, access: Access, pending: &mut Vec<Visit>) {
    // Pushed in reverse, so the names are declared as written.
    let mut patterns = vec![pattern];
    while let Some(pattern) = patterns.pop() {
        match pattern {
            Pattern::Variable(name) => pending.push(Visit::Declare(
                name.text().into(),
                Local::Variable,
                name.text_range(),
            )),
            Pattern::Constant(expr) => pending.push(Visit::Node(expr, access)),
            Pattern::Structure(_, fields) => {
                patterns.extend(fields.into_iter().map(|(_, pattern)| pattern));
            }
            Pattern::Tagged(_, _, held) => {
                patterns.extend(held.map(|pattern| *pattern));
            }
            Pattern::Wildcard => {}
        }
    }
}

/// Declares the iterator of an array method for its `with` clause alone, and
/// reads the clause (IEEE 1800-2017 §7.12). The names declared so far end at
/// `start`. Pushed in the order visited.
fn visit_iterator(
    clause: IteratorClause,
    access: Access,
    start: usize,
    blocks: &mut Vec<usize>,
    pending: &mut Vec<Visit>,
) {
    let at = clause
        .declared
        .unwrap_or_else(|| clause.expression.text_range());
    blocks.push(start);
    pending.extend([
        Visit::Declare(clause.name, Local::Variable, at),
        Visit::Node(clause.expression, access),
        Visit::LeaveScope(start),
    ]);
}

/// What a statement uses a name for, which decides what the name needs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    /// A value is read, so a variable of the scope is an error.
    Read,
    /// A function body's untaken arm still has its usual static checks.
    /// A query in it only needs its argument's type.
    UntakenRead,
    /// A constant expression must also read constant values in its selects.
    Constant,
    /// A constant expression whose conditional operands were already checked.
    EvaluatedConstant,
    /// A name shall resolve and need not have a constant value: a type
    /// reference, or a select of a path, whose index has a value only where
    /// the statement runs.
    Names,
    /// A select of a path outside a type query. Its names need no constant
    /// value, as with `Names`, but a method in it that writes still writes,
    /// where the statement runs, so a `const` variable it names is an error.
    Index,
    /// An [`Access::Index`] of a constant function that a skipped operand
    /// calls. The call reads the index where the statement runs, so a
    /// variable of the scope is an error there, as it is for a call that runs.
    ConstantIndex,
    /// A select in an arm that is not taken.
    UntakenIndex,
    /// A value is assigned.
    Write,
}

impl Access {
    fn reads_value(self) -> bool {
        matches!(self, Self::Read | Self::UntakenRead | Self::ConstantIndex)
            || self.requires_constant()
    }

    fn requires_constant(self) -> bool {
        matches!(self, Self::Constant | Self::EvaluatedConstant)
    }

    /// Whether a call read this way runs where the statement does. The index
    /// of a select is computed there as any other operand is.
    fn runs_call(self) -> bool {
        matches!(self, Self::Read | Self::Index | Self::ConstantIndex) || self.requires_constant()
    }

    /// The access of an arm that is not taken.
    fn untaken(self) -> Self {
        match self {
            Self::Read => Self::UntakenRead,
            Self::Index | Self::ConstantIndex => Self::UntakenIndex,
            Self::Constant => Self::Names,
            other => other,
        }
    }
}

/// A statically referenced call and the defaults it uses, each with the
/// position of its port.
struct ReferencedCall {
    function: ast::FunctionDecl,
    node: SyntaxNode,
    defaults: Vec<(usize, SyntaxNode)>,
    access: Access,
    /// The call stands in the operand of a type query, or is reached from
    /// one that does. The query reads the type the function returns and runs
    /// nothing (IEEE 1800-2017 §20.6.2), so no function it reaches is called
    /// as a constant function.
    queried: bool,
}

/// Whether one of the type query operands met so far holds `call`.
fn in_operand(operands: &[TextRange], call: &SyntaxNode) -> bool {
    operands
        .iter()
        .any(|operand| operand.contains(call.text_range().start))
}

/// Whether the callee reads its first argument for a type.
pub(super) fn is_type_query(callee: &ast::PathExpr) -> bool {
    callee.is_system()
        && callee
            .name()
            .and_then(|name| name.strip_prefix('$'))
            .is_some_and(crate::typing::system::queries_type)
}

/// Each disable statement and the enclosing block it exits.
pub(super) type DisableTargets = HashMap<TextRange, TextRange>;

/// What a fork-join block of a constant function is refused as, met as a
/// statement or as a rule the statements refuse: a constant function may
/// hold none, whatever keyword ends the block.
const PARALLEL_BLOCK: &str = "a parallel block in a constant function";

pub(super) fn body(
    function: &ast::FunctionDecl,
    scope: &dyn Resolver,
) -> Result<DisableTargets, BodyError> {
    function_body(function, scope, None, None, false)
}

/// Omitted directions default to input or inherit the preceding port.
pub(super) fn ports(function: &ast::FunctionDecl) -> Result<(), BodyError> {
    let name = function.name().unwrap_or_default();
    for port in function.ports() {
        if let Some(direction) = port.direction().filter(|&direction| direction != "input") {
            let port_name = port.name().unwrap_or_default();
            return Err(BodyError::Invalid(
                port.syntax().text_range(),
                format!("constant function `{name}` requires input ports (`{port_name}` is `{direction}`)"),
            ));
        }
    }
    Ok(())
}

type ReadSite<'a> = (&'a SkippedReads, Option<&'a [SyntaxNode]>);

#[derive(Clone, Copy)]
enum WalkSite<'a> {
    Expression(Option<ReadSite<'a>>),
    FunctionBody(Option<ReadSite<'a>>),
    /// The body of a constant function that a skipped operand calls, which
    /// computes the indexes of its selects where their statements run.
    ConstantBody(Option<ReadSite<'a>>),
    /// An operand of a body that is running. [`body`] checked its names in
    /// their scopes, so only the calls in it are followed.
    RunningBody(ReadSite<'a>),
}

impl<'a> WalkSite<'a> {
    fn skipped_reads(self) -> Option<ReadSite<'a>> {
        match self {
            Self::Expression(reads) | Self::FunctionBody(reads) | Self::ConstantBody(reads) => {
                reads
            }
            Self::RunningBody(reads) => Some(reads),
        }
    }

    fn names_checked(self) -> bool {
        matches!(self, Self::RunningBody(_))
    }

    /// The access of a path's select. A type query needs no value, a
    /// constant expression requires a constant index, and a statement
    /// evaluates the index when it runs.
    fn select_access(self, path: Access) -> Access {
        match path {
            Access::Names | Access::Constant | Access::EvaluatedConstant => path,
            Access::UntakenRead | Access::UntakenIndex => Access::UntakenIndex,
            Access::Read | Access::Index | Access::ConstantIndex | Access::Write => match self {
                Self::ConstantBody(_) => Access::ConstantIndex,
                _ => Access::Index,
            },
        }
    }
}

/// Keep the primary failure that controls a retry and every independent
/// read of a port awaiting an override. A name error does not change scope.
#[derive(Default)]
struct ReadErrors {
    has_primary: bool,
    diagnostics: Diagnostics,
}

impl ReadErrors {
    fn record(&mut self, checked: Result<(), BodyError>) {
        if let Err(error) = checked {
            if !matches!(error, BodyError::UndeterminedRead(..)) {
                if self.has_primary {
                    return;
                }
                self.has_primary = true;
            }
            error.report(&mut self.diagnostics);
        }
    }

    fn finish<T>(mut self, walked: Result<T, BodyError>) -> Result<T, BodyError> {
        if self.diagnostics.is_empty() {
            return walked;
        }
        if let Err(error) = walked {
            self.record(Err(error));
        }
        Err(BodyError::Reported(Box::new(self.diagnostics)))
    }
}

/// Check constant reads, descending into conditionals that were only typed.
pub(super) fn constant_expression(
    node: &SyntaxNode,
    site: &dyn Resolver,
    evaluated: bool,
) -> Result<(), BodyError> {
    let access = if evaluated {
        Access::EvaluatedConstant
    } else {
        Access::Constant
    };
    let mut calls = Vec::new();
    walk(
        vec![Visit::Node(node.clone(), access)],
        Vec::new(),
        site,
        WalkSite::Expression(None),
        Some(&mut calls),
        None,
    )?;
    Ok(())
}

/// Check a constant expression's operand that is typed but not run. Its
/// reads shall be constant, as in an evaluated one, and so shall the
/// defaults of the calls in it, which are read among the arguments before
/// them and in their declaration scope though no call runs (IEEE 1800-2017
/// §11.4.7, §13.5.3, §23.9). An operand in the body of a constant function
/// that runs may read the variables of the function, so only its calls are
/// held to the rule. Returns the functions it references so the caller can
/// check their bodies.
pub(super) fn skipped_operand(
    node: &SyntaxNode,
    site: &dyn Resolver,
    reads: &SkippedReads,
    check_defaults: Option<&mut DefaultCheck<'_>>,
) -> Result<Vec<ast::FunctionDecl>, BodyError> {
    let path: ReadSite<'_> = (reads, Some(&[]));
    let (access, walk_site) = if site.permits_function_local_reads() {
        (Access::Read, WalkSite::RunningBody(path))
    } else {
        (Access::Constant, WalkSite::Expression(Some(path)))
    };
    let mut calls = Vec::new();
    walk(
        vec![Visit::Node(node.clone(), access)],
        Vec::new(),
        site,
        walk_site,
        Some(&mut calls),
        None,
    )?;
    referenced_bodies(calls, site, Some(reads), check_defaults)
}

/// The expression checker has already typed this operand's arguments in
/// their own contexts (including type queries). Start at its user functions.
/// With `queried`, the operand is that of a type query and every call in it
/// is read for a type; otherwise only a call inside a type query of it is.
pub(super) fn typed_call_tree(
    node: &SyntaxNode,
    site: &dyn Resolver,
    active: Option<&str>,
    queried: bool,
) -> Result<Vec<ast::FunctionDecl>, BodyError> {
    let mut calls = Vec::new();
    let mut operands = Vec::new();
    for node in std::iter::once(node.clone()).chain(node.descendants()) {
        let (function, args, at) = match node.kind() {
            TYPE_EXPR => {
                operands.push(node.text_range());
                continue;
            }
            CALL => {
                let call = ast::Call::from_syntax(node);
                let Some(callee) = call.callee() else {
                    continue;
                };
                if is_type_query(&callee) {
                    let operand = super::Evaluator::arguments(&call).into_iter().next();
                    operands.extend(operand.map(|operand| operand.syntax().text_range()));
                    continue;
                }
                let segments: Vec<_> = callee.segments().collect();
                let names: Vec<_> = segments.iter().map(String::as_str).collect();
                let Some(function) = site.function(&names) else {
                    continue;
                };
                (function, call.args(), call.syntax().clone())
            }
            TASK_ENABLE | EXPR_STMT => {
                let Some((function, path)) = function_called_by_name(&node, &[], site)? else {
                    continue;
                };
                (function, None, path)
            }
            _ => continue,
        };
        // The executing function has already checked its own body.
        if active.is_none() || function.name() != active {
            record_call(
                function,
                args.as_ref(),
                &at,
                Access::Names,
                queried || in_operand(&operands, &at),
                Some(&mut calls),
            )?;
        }
    }
    referenced_bodies(calls, site, None, None)
}

type DefaultCheck<'a> = dyn FnMut(&ast::FunctionDecl, &dyn Resolver) -> Result<(), BodyError> + 'a;

fn referenced_bodies(
    calls: Vec<ReferencedCall>,
    site: &dyn Resolver,
    reads: Option<&SkippedReads>,
    mut check_defaults: Option<&mut DefaultCheck<'_>>,
) -> Result<Vec<ast::FunctionDecl>, BodyError> {
    // A function that a call for a value reaches is a constant function,
    // whatever type query names it too. Those calls and what they reach are
    // entered first, so a type query records only what nothing else did.
    let (mut queried, mut pending): (Vec<_>, Vec<_>) = calls
        .into_iter()
        .map(|call| {
            (
                call,
                site,
                reads.map(|reads| (reads, Vec::new())),
                reads.is_some(),
            )
        })
        .partition(|(call, ..)| call.queried);
    let mut checked = Vec::new();
    let mut functions = Vec::new();
    let mut checked_defaults = Vec::new();
    let mut checked_constant_defaults = Vec::new();
    while let Some((call, scope, caller, constant_context)) =
        pending.pop().or_else(|| queried.pop())
    {
        let in_query = call.queried;
        let lexical = FunctionScope::new(scope, &call.function);
        let mut callees = Vec::new();
        let needs_body_values = call.access.runs_call();
        // Reading a nested call for its value makes its callee a constant
        // function too. Its actuals can still read the calling frame's locals.
        let constant_call = constant_context && !in_query && needs_body_values;
        if let Some(check) = &mut check_defaults {
            if constant_call && !checked_constant_defaults.contains(&call.function) {
                check(&call.function, lexical.resolver())?;
                checked_constant_defaults.push(call.function.clone());
            }
        }
        let body = caller.as_ref().and_then(|(reads, path)| {
            if !reads.fold_predicates || !needs_body_values {
                return None;
            }
            let mut body_path = path.clone();
            body_path.push(call.node.clone());
            reads.has_site(&body_path).then_some((*reads, body_path))
        });
        if let Some((reads, path)) = &body {
            if let Some(diagnostics) = reads.probe_diagnostics(path) {
                if diagnostics.has_errors() {
                    return Err(BodyError::Reported(Box::new(diagnostics.clone())));
                }
            }
        }
        // The probe ran this call to its end. It checked the defaults of
        // each call it reached and each index it computed, and the others
        // are not used.
        let ran = body
            .as_ref()
            .is_some_and(|(reads, path)| reads.probe_checked(path));
        if body.is_some() || !checked.contains(&(call.function.syntax().clone(), constant_call)) {
            if in_query {
                scope.enter_queried_function(&call.function);
            } else {
                scope
                    .enter_constant_function(&call.function)
                    .map_err(|message| {
                        BodyError::Invalid(call.node.text_range(), message.into())
                    })?;
            }
            if body.is_none() {
                checked.push((call.function.syntax().clone(), constant_call));
                functions.push(call.function.clone());
            }
            ports(&call.function)?;
            function_body(
                &call.function,
                lexical.resolver(),
                Some(&mut callees),
                if let Some((reads, path)) = &body {
                    Some((*reads, Some(path.as_slice())))
                } else if let Some(reads) = reads.filter(|reads| !reads.fold_predicates) {
                    Some((reads, Some(&[])))
                } else if let Some((reads, path)) = &caller {
                    // A recursive reference has no new argument frame. The
                    // probe that ran the enclosing call has followed it.
                    (needs_body_values && !reads.probe_checked(path)).then_some((*reads, None))
                } else {
                    None
                },
                check_defaults.is_some() && constant_call && !ran,
            )?;
        }
        // Nothing a type query reaches runs: neither the body of the function
        // it names nor a default of the call.
        let mut reach = |mut callee: ReferencedCall, caller, constant_context| {
            callee.queried |= in_query;
            let calls = if callee.queried {
                &mut queried
            } else {
                &mut pending
            };
            // Resolve the next declaration from the body or default that
            // references it (IEEE 1800-2017 §23.9).
            calls.push((callee, lexical.declaring_scope(), caller, constant_context));
        };
        // Before any predicate is folded, every body is typed at the root,
        // so what a call in one reads in its defaults is recorded there.
        let body = body.or_else(|| {
            reads
                .filter(|reads| !reads.fold_predicates)
                .map(|reads| (reads, Vec::new()))
        });
        // A call whose value nothing reads leaves the calls in its body
        // unread too. The first pass still checks their defaults: it walks a
        // body once for all of its calls, and one of those may be read.
        let body_unread = !needs_body_values && reads.is_none_or(|reads| reads.fold_predicates);
        for mut callee in callees.drain(..) {
            if body_unread && matches!(callee.access, Access::Read | Access::Index) {
                callee.access = callee.access.untaken();
            }
            reach(callee, body.clone(), constant_call && !ran);
        }
        // Constant defaults were checked together in their declaration scope.
        if constant_call {
            continue;
        }
        // A call that is not reached uses no default. The names in one
        // still resolve.
        let unreached = matches!(call.access, Access::UntakenRead | Access::UntakenIndex)
            || caller
                .as_ref()
                .is_some_and(|(reads, path)| !path.is_empty() && reads.probe_checked(path));
        let formals = caller
            .as_ref()
            .and_then(|(reads, path)| reads.default_formals(path, &call.node))
            .unwrap_or_default();
        // A default shall be constant whichever function makes the call, so
        // a call in a body reads it as a call in the operand does. A call
        // that no value is read of reads no value of its default.
        let default_access = match call.access {
            _ if unreached => Access::Names,
            Access::Read => Access::Constant,
            access => access,
        };
        for (index, default) in call.defaults {
            // Each call reads a default it uses with its own arguments, and
            // typing recorded what it found there for this call alone. An
            // arm one call leaves is read by another that binds the
            // condition otherwise, so only the same use is checked once.
            let frame = caller.as_ref().map(|(reads, path)| {
                let path = SkippedReads::default_use(path, &default, &call.node);
                (*reads, path)
            });
            let key = (
                default.clone(),
                default_access,
                frame.as_ref().map(|(_, path)| path.clone()),
            );
            if !checked_defaults.contains(&key) {
                checked_defaults.push(key);
                // Earlier arguments are local to a default (§23.9). A
                // skipped constant operand also needs their resolved types
                // to distinguish an enum query from a struct member read.
                let ports: Vec<_> = call.function.ports().collect();
                let mut earlier = Vec::new();
                let mut bound = BTreeMap::new();
                for (position, port) in ports.iter().take(index).enumerate() {
                    let Some(name) = port.name() else { continue };
                    earlier.push((name.to_owned(), Local::Port(port_name_range(port))));
                    if let Some(Some(ty)) = formals.get(position) {
                        bound.insert(
                            identifier_key(name).to_owned(),
                            Binding::variable(ty.clone()),
                        );
                    }
                }
                let default_scope = super::SignatureScope {
                    parent: lexical.resolver(),
                    names: super::SignatureNames::Arguments(&bound),
                    values: None,
                    constant_call: false,
                    default: Some((&ports, index)),
                };
                let checked = walk(
                    vec![Visit::Node(default, default_access)],
                    earlier,
                    &default_scope,
                    WalkSite::FunctionBody(
                        frame
                            .as_ref()
                            .map(|(reads, path)| (*reads, Some(path.as_slice()))),
                    ),
                    Some(&mut callees),
                    None,
                );
                if let (Err(_), Some((reads, path))) = (&checked, &frame) {
                    // The body that makes the call has yet to be typed, so
                    // the arms of the default are not known.
                    if !reads.has_site(path) {
                        reads.untyped_default.set(true);
                    }
                }
                checked?;
                // A call in the default is made by this use of it.
                for callee in callees.drain(..) {
                    reach(callee, frame.clone(), false);
                }
            }
        }
    }
    Ok(functions)
}

fn function_body(
    function: &ast::FunctionDecl,
    scope: &dyn Resolver,
    calls: Option<&mut Vec<ReferencedCall>>,
    reads: Option<ReadSite<'_>>,
    computes_indexes: bool,
) -> Result<DisableTargets, BodyError> {
    let mut locals: Vec<(String, Local)> = Vec::new();
    for port in function.ports() {
        // Two arguments of one name are declared twice in the scope of the
        // function, as two locals are.
        let Some(name) = port.name() else {
            continue;
        };
        if locals
            .iter()
            .any(|(seen, _)| identifier_key(seen) == identifier_key(name))
        {
            return Err(declared_twice(name, port_name_range(&port)));
        }
        locals.push((name.to_owned(), Local::Port(port_name_range(&port))));
    }
    if let Some(name) = function.name() {
        locals.push((name.to_owned(), Local::FunctionResult));
    }
    // The blocks of the body name their scope before it declares anything.
    declare_block_names(&mut locals, 0, function.syntax())?;
    // The header reads the names of the scope as the body does.
    check_header(function.syntax(), &locals)?;
    // Walk in declaration order, including both arms of a branch. Keep the
    // traversal off the call stack for long expressions.
    let mut pending: Vec<_> = function
        .syntax()
        .children()
        .filter(|n| matches!(n.kind(), BLOCK_ITEM | STMT))
        .map(|node| Visit::Node(node, Access::Read))
        .collect();
    pending.reverse();
    let site = if computes_indexes {
        WalkSite::ConstantBody(reads)
    } else {
        WalkSite::FunctionBody(reads)
    };
    // The rules of the body that need neither a type nor a scope, a jump
    // outside a loop, a `return` the function does not return and a timing
    // control, are read once from its syntax before the body is walked; a
    // loop variable is reported where the header is read.
    let refusals = body_rules::refusals(
        Body::Function {
            void: function.return_type() == Some("void"),
        },
        function.statements(),
    );
    walk(pending, locals, scope, site, calls, Some(&refusals))
}

fn walk(
    pending: Vec<Visit>,
    locals: Vec<(String, Local)>,
    scope: &dyn Resolver,
    site: WalkSite<'_>,
    calls: Option<&mut Vec<ReferencedCall>>,
    refusals: Option<&Refusals>,
) -> Result<DisableTargets, BodyError> {
    let mut errors = ReadErrors::default();
    let walked = walk_on(pending, locals, scope, site, calls, refusals, &mut errors);
    errors.finish(walked)
}

fn walk_on(
    mut pending: Vec<Visit>,
    mut locals: Vec<(String, Local)>,
    scope: &dyn Resolver,
    site: WalkSite<'_>,
    mut calls: Option<&mut Vec<ReferencedCall>>,
    refusals: Option<&Refusals>,
    errors: &mut ReadErrors,
) -> Result<DisableTargets, BodyError> {
    let at_site = matches!(site, WalkSite::Expression(_));
    let mut disable_targets = DisableTargets::new();
    let mut declared_enum = None;
    // Where each enclosing block began in `locals`.
    let mut blocks: Vec<usize> = Vec::new();
    // The operands of the type queries met so far, each read for a type.
    let mut operands: Vec<TextRange> = Vec::new();
    while let Some(visit) = pending.pop() {
        let (node, mut access) = match visit {
            Visit::Node(node, access) => (node, access),
            Visit::PredicateTerm(term, access) => {
                match term {
                    Term::Truth(expr) => pending.push(Visit::Node(expr, access)),
                    Term::Match {
                        operand, pattern, ..
                    } => {
                        // Each pattern opens a scope of its own, which ends
                        // where the first branch does.
                        blocks.push(locals.len());
                        visit_pattern(Pattern::at(&pattern)?, access, &mut pending);
                        pending.push(Visit::Node(operand, access));
                    }
                }
                continue;
            }
            Visit::MatchArm(item, access) => {
                let start = locals.len();
                blocks.push(start);
                pending.push(Visit::LeaveScope(start));
                declare_block_names(&mut locals, start, item.syntax())?;
                if let Some(body) = item.statement() {
                    pending.push(Visit::Node(body.syntax().clone(), access));
                }
                if let Some(guard) = item.guard() {
                    pending.push(Visit::Node(guard, access));
                }
                visit_pattern(Pattern::of(&item)?, access, &mut pending);
                continue;
            }
            Visit::Declare(name, kind, at) => {
                let base = blocks.last().copied().unwrap_or(0);
                let end = locals.len();
                declare_local(&mut locals, base..end, name, kind, at)?;
                continue;
            }
            Visit::DeclareMember(member, before) => {
                // Enum typing diagnoses repeats within the enum itself.
                if let Some(name) = member.name() {
                    let at = name_range(member.syntax());
                    for name in enum_member_names(name, member.range())? {
                        declare_local(
                            &mut locals,
                            before.clone(),
                            name,
                            Local::ConstantOrType,
                            at,
                        )?;
                    }
                }
                continue;
            }
            Visit::LeaveScope(count) => {
                locals.truncate(count);
                blocks.pop();
                continue;
            }
        };
        if matches!(
            access,
            Access::Read | Access::Index | Access::ConstantIndex | Access::Constant
        ) && site
            .skipped_reads()
            .is_some_and(|(reads, path)| path.is_some_and(|path| reads.is_untaken(path, &node)))
        {
            access = access.untaken();
        }
        // What the body refuses by its syntax alone, other than a loop
        // variable, which is reported where the header is read, whether or
        // not the statement runs.
        if let Some(error) = refusals
            .and_then(|refusals| {
                refusals.at(node.text_range()).iter().find(|refusal| {
                    !matches!(
                        refusal.rule,
                        Rule::LoopVariableOfArray | Rule::LoopVariableTwice { .. }
                    )
                })
            })
            .map(|refusal| refused(refusal, &node))
        {
            return Err(error);
        }
        let message = match node.kind() {
            NONBLOCKING_ASSIGN => Some("a nonblocking assignment in a constant function"),
            PAR_BLOCK => Some(PARALLEL_BLOCK),
            EVENT_TRIGGER => Some("an event trigger in a constant function"),
            PROCD_ASSIGN => Some("a procedural continuous assignment in a constant function"),
            _ => None,
        };
        if let Some(message) = message {
            return Err(BodyError::Invalid(node.text_range(), message.into()));
        }
        if let Some((block, _)) = ast::opened_scope(&node) {
            // The name of the block was declared in the scope around it.
            // The blocks that stand in this one name it before it declares
            // anything; only what the block or the loop declares is
            // discarded on exit.
            pending.push(Visit::LeaveScope(locals.len()));
            blocks.push(locals.len());
            let from = locals.len();
            declare_block_names(&mut locals, from, &block)?;
        }
        match node.kind() {
            // After evaluating a constant expression, the conditional's
            // own evaluator has checked both types and the value reads in
            // the selected arm (or both arms for an ambiguous predicate).
            // A second value-only walk would reject legitimate skipped reads.
            CONDITIONAL_EXPR if access == Access::EvaluatedConstant => continue,
            // The names of an enum a typedef or a data declaration writes as
            // its type stay in the enclosing scope (§6.19). Any other enum,
            // as one among the members of a struct, scopes its names to itself.
            ENUM_DECL if declared_enum.take() != Some(node.text_range()) => {
                pending.push(Visit::LeaveScope(locals.len()));
                blocks.push(locals.len());
            }
            DISABLE_STMT => {
                let statement = ast::DisableStmt::from_syntax(node);
                let range = statement.syntax().text_range();
                let block = statement
                    .target()
                    .and_then(|path| disable_target(&path, &locals))
                    .ok_or_else(|| {
                        (
                            range,
                            "`disable` in a constant function must target an enclosing named block"
                                .to_owned(),
                        )
                    })?;
                disable_targets.insert(range, block);
                continue;
            }
            TF_PORT | ATTRIBUTE => continue,
            // A function called by its name alone, `f;`, is a call with no
            // argument (IEEE 1800-2017 A.6.10). A task or a name of another
            // kind is checked as a path below.
            TASK_ENABLE if node.child_node(CALL).is_none() => {
                if let Some((function, path)) = function_called_by_name(&node, &locals, scope)? {
                    let queried = in_operand(&operands, &path);
                    record_call(function, None, &path, access, queried, calls.as_deref_mut())?;
                    continue;
                }
                // A method that writes its array, called without parentheses
                // (IEEE 1800-2017 Annex A.8.2), assigns to what precedes it in
                // the path, as the call with parentheses does: a statement
                // that is a path alone reads no member of a struct.
                if let Some(path) = node.child_node(PATH_EXPR).filter(writes_array_by_name) {
                    let access = if access == Access::Names {
                        access
                    } else {
                        Access::Write
                    };
                    errors.record(check_path(&path, access, &locals, scope, at_site));
                    pending.extend(
                        path.child_nodes(SELECT)
                            .map(|select| Visit::Node(select, site.select_access(access))),
                    );
                    continue;
                }
            }
            // `void'(f);` calls the function `f;` does (§6.24, A.6.10).
            EXPR_STMT => {
                if let Some((function, path)) = function_called_by_name(&node, &locals, scope)? {
                    let queried = in_operand(&operands, &path);
                    record_call(function, None, &path, access, queried, calls.as_deref_mut())?;
                    continue;
                }
            }
            PATH_EXPR => {
                let path = ast::PathExpr::from_syntax(node.clone());
                access = path_access(&node, access, scope);
                if !site.names_checked() {
                    let checked =
                        check_named(&path, access, &locals, scope, at_site, calls.is_some());
                    errors.record(checked);
                }
            }
            LVALUE => {
                if let Some(path) = node.child_node(PATH_EXPR) {
                    let checked = check_path(&path, Access::Write, &locals, scope, at_site);
                    errors.record(checked);
                } else if let Some(concat) = node.child_node(CONCAT).and_then(ast::Concat::cast) {
                    // Each variable a concatenation names is assigned, and
                    // an operand that names none is an error wherever the
                    // statement stands (IEEE 1364-2005 Annex A.8.5). A
                    // stream or a pattern among them is reported where it would run,
                    // and the variables beside it are checked here.
                    match concat_target_operands(&concat) {
                        Ok(operands) => {
                            for path in operands.variables {
                                let checked = check_path(
                                    path.syntax(),
                                    Access::Write,
                                    &locals,
                                    scope,
                                    at_site,
                                );
                                errors.record(checked);
                            }
                        }
                        // The parser has reported an operand that is the
                        // result of a call.
                        Err(_) if ast::Lvalue::from_syntax(node.clone()).writes_call_result() => {}
                        Err(range) => {
                            errors.record(Err(BodyError::Invalid(range, NO_VARIABLE.into())));
                        }
                    }
                } else if let Some(replication) = node.child_node(REPLICATION) {
                    // A replication repeats values and names no variable
                    // (Annex A.8.5).
                    errors.record(Err(BodyError::Invalid(
                        replication.text_range(),
                        NO_VARIABLE.into(),
                    )));
                } else if let Some(pattern) = PatternTarget::of_lvalue(&node) {
                    // Each member of a pattern is a target too (IEEE
                    // 1800-2017 §10.9, A.8.5).
                    for path in pattern.paths() {
                        let checked = check_path(&path, Access::Write, &locals, scope, at_site);
                        errors.record(checked);
                    }
                }
            }
            _ => {}
        }
        let start = pending.len();
        match node.kind() {
            MIN_TYP_MAX => {
                let values = crate::typing::expr::operands(&node);
                let selected = scope.delay_corner().select(&values);
                for child in node.children() {
                    if matches!(selected, Some(SyntaxElement::Node(value)) if value == &child) {
                        pending.push(Visit::Node(child, access));
                    } else if access != Access::EvaluatedConstant {
                        // The evaluator has already checked the types of
                        // the unselected arms of an evaluated expression.
                        pending.push(Visit::Node(child, Access::Names));
                    }
                }
            }
            TYPE_EXPR => {
                operands.push(node.text_range());
                pending.extend(
                    node.children()
                        .map(|child| Visit::Node(child, Access::Names)),
                );
            }
            PATH_EXPR => pending.extend(node.children().map(|child| {
                let access = if child.kind() == SELECT {
                    site.select_access(access)
                } else {
                    access
                };
                Visit::Node(child, access)
            })),
            IF_STMT if let Some(terms) = super::predicate_of(&node) => {
                let statement = ast::IfStmt::from_syntax(node.clone());
                let start = locals.len();
                let opened = terms
                    .iter()
                    .filter(|term| matches!(term, Term::Match { .. }))
                    .count();
                // Pushed in the order they run.
                pending.extend(
                    terms
                        .into_iter()
                        .map(|term| Visit::PredicateTerm(term, access)),
                );
                let branch = |arm: ast::Stmt| Visit::Node(arm.syntax().clone(), access);
                pending.extend(statement.then_branch().map(branch));
                pending.extend((0..opened).map(|_| Visit::LeaveScope(start)));
                pending.extend(statement.else_branch().map(branch));
            }
            CONDITIONAL_EXPR
                if let Some(terms) = node
                    .children()
                    .next()
                    .and_then(|condition| predicate_terms(&condition)) =>
            {
                let start = locals.len();
                let opened = terms
                    .iter()
                    .filter(|term| matches!(term, Term::Match { .. }))
                    .count();
                pending.extend(
                    terms
                        .into_iter()
                        .map(|term| Visit::PredicateTerm(term, access)),
                );
                // The first branch is read among the pattern variables, the
                // second without them. A branch that is a string literal is
                // no node.
                let operands = crate::typing::expr::operands(&node);
                for (position, operand) in operands.iter().enumerate().skip(1) {
                    if let SyntaxElement::Node(arm) = operand {
                        pending.push(Visit::Node(arm.clone(), access));
                    }
                    if position == 1 {
                        pending.extend((0..opened).map(|_| Visit::LeaveScope(start)));
                    }
                }
            }
            CASE_STMT if ast::CaseStmt::from_syntax(node.clone()).is_matches() => {
                let case = ast::CaseStmt::from_syntax(node);
                pending.extend(case.selector().map(|expr| Visit::Node(expr, access)));
                for arm in case.arms() {
                    pending.push(match ast::CaseItem::cast(arm.clone()) {
                        Some(item) => Visit::MatchArm(item, access),
                        None => Visit::Node(arm, access),
                    });
                }
            }
            FOREACH_STMT => {
                // The loop variables are variables of the body alone. Visits
                // pushed here run in the order pushed, all before the body
                // and all before the scope they opened is left.
                let foreach = ast::ForeachStmt::from_syntax(node.clone());
                let mut names: Vec<(String, TextRange)> = Vec::new();
                for variable in foreach.loop_variable_slots().into_iter().flatten() {
                    let twice = refusals
                        .map(|refusals| refusals.at(variable.text_range()))
                        .is_some_and(|found| {
                            found.iter().any(|refusal| {
                                matches!(refusal.rule, Rule::LoopVariableTwice { .. })
                            })
                        });
                    if twice {
                        return Err(BodyError::DeclaredTwice(
                            variable.text_range(),
                            format!(
                                "`{}` is declared twice in the header of this `foreach`",
                                variable.text()
                            ),
                        ));
                    }
                    names.push((variable.text().to_owned(), variable.text_range()));
                }
                pending.extend(
                    names
                        .into_iter()
                        .map(|(name, at)| Visit::Declare(name, Local::Variable, at)),
                );
                pending.extend(node.children().map(|child| Visit::Node(child, access)));
            }
            CALL => {
                let clause = call_children(
                    ast::Call::from_syntax(node),
                    access,
                    &locals,
                    scope,
                    site,
                    &mut pending,
                    &mut operands,
                    calls.as_deref_mut(),
                    errors,
                )?;
                if let Some(clause) = clause {
                    visit_iterator(clause, access, locals.len(), &mut blocks, &mut pending);
                }
            }
            MEMBER_EXPR => {
                pending.extend(children_in_scope(&node).map(|child| Visit::Node(child, access)));
                if let Some(clause) = IteratorClause::of_call(&node) {
                    visit_iterator(clause, access, locals.len(), &mut blocks, &mut pending);
                }
            }
            PATTERN_ITEM => {
                // The target type decides whether a bare key reads an index
                // or names a struct member. Leave that key to pattern typing.
                let item = ast::PatternItem::from_syntax(node);
                let member = item
                    .key()
                    .filter(|key| crate::typing::constructs::member_key(key).is_some());
                pending.extend(
                    item.syntax()
                        .children()
                        .filter(|child| Some(child) != member.as_ref())
                        .map(|node| Visit::Node(node, access)),
                );
            }
            // The name after `tagged` is a member, not one of this scope.
            TAGGED_EXPR => pending.extend(
                node.children()
                    .skip(1)
                    .map(|value| Visit::Node(value, access)),
            ),
            DATA_TYPE => {
                // A rule of the grammar, so it holds in a statement the call
                // does not reach as well.
                if node.child_node(TYPE_EXPR).is_some() {
                    if let Some(dimension) = node.child_node(DIMENSION) {
                        return Err(BodyError::Invalid(
                            dimension.text_range(),
                            TYPE_OPERATOR_RANGE.to_owned(),
                        ));
                    }
                }
                // The name of a type is read as a type: a block of the scope
                // named the same keeps it a type, as Verilator 5.054 reads
                // a declaration before the block. The rest of the type, its
                // ranges, is read as the statement reads.
                for child in node.children() {
                    if child.kind() == PATH_EXPR {
                        if !site.names_checked() {
                            let checked = check_type_name(&child, access, &locals, scope, at_site);
                            errors.record(checked);
                        }
                    } else {
                        pending.push(Visit::Node(child, access));
                    }
                }
            }
            VAR_DECL | PARAM_DECL => {
                let kind = match ast::VarDecl::cast(node.clone()) {
                    Some(decl) if decl.is_const() => Local::ConstVariable,
                    Some(_) => Local::Variable,
                    None => Local::ConstantOrType,
                };
                declared_enum = declares_enum(&node).map(|declared| declared.syntax().text_range());
                for child in node.children() {
                    if matches!(child.kind(), DECL_ITEM | PARAM_ASSIGN) {
                        if let Some(declared) = child.child_node(NAME) {
                            pending.push(Visit::Declare(
                                declared.text().to_owned(),
                                kind,
                                declared.text_range(),
                            ));
                        }
                    }
                    pending.push(Visit::Node(child, access));
                }
            }
            ENUM_DECL => {
                let declaration = ast::EnumDecl::from_syntax(node);
                let before = blocks.last().copied().unwrap_or(0)..locals.len();
                if let Some(base) = declaration.base_type() {
                    pending.push(Visit::Node(base.syntax().clone(), access));
                }
                for member in declaration.names() {
                    // The initializer sees only the preceding members. Its
                    // own declarations use their full lexical scope.
                    if let Some(value) = member.value() {
                        pending.push(Visit::Node(value, access));
                    }
                    pending.push(Visit::DeclareMember(member, before.clone()));
                }
            }
            TYPEDEF_DECL => {
                let decl = ast::TypedefDecl::from_syntax(node);
                // Only a directly defined enum exports its members after the typedef.
                declared_enum =
                    declares_enum(decl.syntax()).map(|declared| declared.syntax().text_range());
                pending.extend(
                    decl.syntax()
                        .children()
                        .map(|child| Visit::Node(child, access)),
                );
                if let Some(name) = decl.name() {
                    let kind = if decl.is_forward() {
                        Local::ForwardType
                    } else {
                        Local::Typedef
                    };
                    pending.push(Visit::Declare(
                        name.to_owned(),
                        kind,
                        name_range(decl.syntax()),
                    ));
                }
            }
            _ => pending.extend(node.children().map(|child| Visit::Node(child, access))),
        }
        pending[start..].reverse();
    }
    Ok(disable_targets)
}

/// Declares the names of the blocks that stand in the scope of `container`,
/// in source order, before the scope declares anything of its own. A name is
/// declared for the whole of the scope it stands in, before the block as
/// after it (IEEE 1800-2017 §3.13 f), §23.9), and the collection is the one
/// elaboration declares the same names from.
fn declare_block_names(
    locals: &mut Vec<(String, Local)>,
    from: usize,
    container: &SyntaxNode,
) -> Result<(), BodyError> {
    for (block, label) in ast::block_names(container) {
        declare_local(
            locals,
            from..locals.len(),
            label.text().to_owned(),
            Local::Block {
                block: block.text_range(),
                label: label.text_range(),
            },
            label.text_range(),
        )?;
    }
    Ok(())
}

/// The header of the function `node` reads no name of a block of its body
/// as a value: a range of the type it returns, of an argument the header
/// writes or of a port the body declares, and the default of an argument. A
/// name is declared for the whole of the scope the block stands in, before
/// the block as after it (IEEE 1800-2017 §3.13 f), §23.9)), and the header
/// reads the names of the scope as a statement of the body does; a type is
/// still named by a block of the scope, and a function the block is named
/// after is not called through the name. The ranges and the defaults are
/// evaluated where a call binds them, so this reads the names alone, and
/// the errors are those of the body.
fn check_header(node: &SyntaxNode, locals: &[(String, Local)]) -> Result<(), BodyError> {
    // The iterators of the array methods of the header, each with the one
    // around it. An iterator hides a block of its name in its own `with`
    // clause (IEEE 1800-2017 §7.12).
    let mut iterators: Vec<(String, Option<usize>)> = Vec::new();
    let is_block_name =
        |name: &str, iterators: &[(String, Option<usize>)], mut within: Option<usize>| {
            while let Some((iterator, around)) = within.and_then(|at| iterators.get(at)) {
                if iterator == identifier_key(name) {
                    return false;
                }
                within = *around;
            }
            matches!(local(locals, name), Some(Local::Block { .. }))
        };
    let mut pending: Vec<(SyntaxNode, Option<usize>)> = node
        .children()
        .take_while(|node| node.kind() != NAME)
        .chain(node.child_node(ARG_LIST))
        .chain(
            node.child_nodes(BLOCK_ITEM)
                .filter_map(|item| item.child_node(TF_PORT)),
        )
        .map(|node| (node, None))
        .collect();
    while let Some((node, within)) = pending.pop() {
        let children: Vec<SyntaxNode> = match node.kind() {
            PATH_EXPR => {
                if let Some(name) = node.child_text(PATH_NAME) {
                    if is_block_name(name, &iterators, within) {
                        return Err(BodyError::Invalid(node.text_range(), block_read(name)));
                    }
                }
                // The selects of the path read names of their own.
                node.children().collect()
            }
            ATTRIBUTE | REJECTED_PORT_DEFAULT => continue,
            // The name after `tagged` is a member, not one of this scope.
            TAGGED_EXPR => node.children().skip(1).collect(),
            // A bare key may name a struct member, as in the body.
            PATTERN_ITEM => {
                let item = ast::PatternItem::from_syntax(node);
                let member = item
                    .key()
                    .filter(|key| crate::typing::constructs::member_key(key).is_some());
                item.syntax()
                    .children()
                    .filter(|child| Some(child) != member.as_ref())
                    .collect()
            }
            CALL | MEMBER_EXPR => {
                // A function the block is named after is not called through
                // the name, as in the body.
                if let Some(callee) = ast::Call::cast(node.clone()).and_then(|call| call.callee()) {
                    let name = callee.name().unwrap_or_default();
                    if callee.segments().nth(1).is_none() && is_block_name(name, &iterators, within)
                    {
                        return Err(BodyError::Invalid(
                            callee.syntax().text_range(),
                            not_a_function(name),
                        ));
                    }
                }
                if let Some(clause) = IteratorClause::of_call(&node) {
                    iterators.push((clause.name, within));
                    pending.push((clause.expression, Some(iterators.len() - 1)));
                }
                children_in_scope(&node).collect()
            }
            DATA_TYPE => node
                .children()
                .filter(|child| child.kind() != PATH_EXPR)
                .collect(),
            _ => node.children().collect(),
        };
        pending.extend(children.into_iter().map(|child| (child, within)));
    }
    Ok(())
}

/// The error of a read of the name of a block as a value.
fn block_read(name: &str) -> String {
    format!("`{name}` names a block, not a value")
}

/// The error of a call of a name that declares no function.
fn not_a_function(name: &str) -> String {
    format!("`{name}` names a declaration that is not a function")
}

/// Resolve the first name lexically. Any remaining names must descend
/// through named blocks enclosing this statement in the same function. A
/// select, `disable work[0];`, names no block: the parser reports the one
/// after the last name.
fn disable_target(path: &ast::PathExpr, locals: &[(String, Local)]) -> Option<TextRange> {
    if path.selects().next().is_some() {
        return None;
    }
    let mut segments = path.segments();
    let first = segments.next()?;
    let index = locals
        .iter()
        .rposition(|(name, _)| identifier_key(name) == identifier_key(&first))?;
    let Local::Block {
        block: mut target, ..
    } = locals[index].1
    else {
        return None;
    };
    let site = path.syntax().text_range().start;
    if !target.contains(site) {
        return None;
    }
    let mut nested = locals[index + 1..]
        .iter()
        .filter_map(|(name, local)| match local {
            Local::Block { block, .. } if block.contains(site) => Some((name, *block)),
            _ => None,
        });
    for segment in segments {
        let (name, range) = nested.next()?;
        if identifier_key(name) != identifier_key(&segment) {
            return None;
        }
        target = range;
    }
    Some(target)
}

/// An enum query reads its receiver and any selects only for their type.
fn path_access(node: &SyntaxNode, access: Access, scope: &dyn Resolver) -> Access {
    if access.requires_constant()
        && node
            .child_text(PATH_NAME)
            .is_some_and(|name| enum_type_query(node, name, scope))
    {
        Access::Names
    } else {
        access
    }
}

fn local(locals: &[(String, Local)], name: &str) -> Option<Local> {
    locals
        .iter()
        .rev()
        .find(|(bound, _)| identifier_key(bound) == identifier_key(name))
        .map(|(_, kind)| *kind)
}

/// The error of a second declaration of `name` in one scope, at the name.
pub(super) fn declared_twice(name: &str, at: TextRange) -> BodyError {
    BodyError::DeclaredTwice(
        at,
        format!("`{}` is declared twice in this scope", identifier_key(name)),
    )
}

/// What a rule the statements of a constant function refuse says, where it
/// stands. The rules are those of any function and of any loop (IEEE 1800
/// §12.8, §12.7.3, §13.4, §13.4.1), which both references refuse alike.
fn refused(refusal: &Refusal, node: &SyntaxNode) -> BodyError {
    let name = || node.text_at(refusal.at);
    let message = match refusal.rule {
        Rule::Jump { keyword } => format!("a `{keyword}` outside a loop in a constant function"),
        Rule::JumpAcrossFork { keyword } => format!(
            "a `{keyword}` inside a fork-join block of a constant function, to control a loop \
             outside the block"
        ),
        Rule::ReturnOutsideBody => {
            "a `return` outside the body of a task or a function in a constant function".to_owned()
        }
        Rule::ReturnInFork => {
            "a `return` inside a fork-join block of a constant function".to_owned()
        }
        Rule::ReturnsWithValue => {
            "a `return` with a value in a constant function declared `void`".to_owned()
        }
        Rule::ReturnsWithoutValue => "a `return` without a value in a constant function".to_owned(),
        Rule::Timing(Timing::Wait | Timing::WaitOrder) => {
            "a wait in a constant function".to_owned()
        }
        Rule::Timing(_) | Rule::TimingWithinStatement(_) | Rule::TimingInFinal(_) => {
            "a timing control in a constant function".to_owned()
        }
        // The rule of a function is met first, and says what a constant
        // function refuses the block as.
        Rule::JoinedFork => PARALLEL_BLOCK.to_owned(),
        Rule::LoopVariableOfArray => format!(
            "`{}` is a loop variable that hides the array name in this `foreach`",
            name()
        ),
        Rule::LoopVariableTwice { .. } => format!(
            "`{}` is declared twice in the header of this `foreach`",
            name()
        ),
    };
    if matches!(refusal.rule, Rule::LoopVariableTwice { .. }) {
        BodyError::DeclaredTwice(refusal.at, message)
    } else {
        BodyError::Invalid(refusal.at, message)
    }
}

/// Insert a declaration after checking the real names in its lexical scope.
fn declare_local(
    locals: &mut Vec<(String, Local)>,
    scope: std::ops::Range<usize>,
    name: String,
    kind: Local,
    at: TextRange,
) -> Result<(), BodyError> {
    let previous = locals[scope].iter().rev().find(|(seen, local)| {
        *local != Local::FunctionResult && identifier_key(seen) == identifier_key(&name)
    });
    if let Some((_, previous)) = previous {
        let port = match previous {
            Local::Port(range) => Some(*range),
            _ => None,
        };
        let completes_port =
            port.is_some() && matches!(kind, Local::Variable | Local::ConstVariable);
        let forward_typedef = matches!(
            (previous, kind),
            (Local::ForwardType, Local::ForwardType | Local::Typedef)
                | (Local::Typedef, Local::ForwardType)
        );
        if !completes_port && !forward_typedef {
            // An argument is entered before the body whatever its place in
            // it, so of the two declarations the later in the text is the
            // error's, as it is for two of the body. The name of a block is
            // declared for its whole scope, so a name the scope declares
            // beside a block is reported where the block is named; of two
            // blocks, at the second.
            let reported = match previous {
                Local::Port(range) if range.start > at.start => *range,
                Local::Block { label, .. } if !matches!(kind, Local::Block { .. }) => *label,
                _ => at,
            };
            return Err(declared_twice(&name, reported));
        }
    }
    locals.push((name, kind));
    Ok(())
}

/// The range of the name a port declares: in its declarator when it has
/// one, as `input int x` does, and after the direction when it has none.
fn port_name_range(port: &ast::TfPort) -> TextRange {
    port.syntax()
        .child_node(DECL_ITEM)
        .and_then(|item| item.child_node(NAME))
        .or_else(|| port.syntax().child_node(NAME))
        .map_or_else(|| port.syntax().text_range(), |name| name.text_range())
}

#[allow(clippy::too_many_arguments)]
fn call_children(
    call: ast::Call,
    access: Access,
    locals: &[(String, Local)],
    scope: &dyn Resolver,
    site: WalkSite<'_>,
    pending: &mut Vec<Visit>,
    operands: &mut Vec<TextRange>,
    calls: Option<&mut Vec<ReferencedCall>>,
    errors: &mut ReadErrors,
) -> Result<Option<IteratorClause>, BodyError> {
    let Some(callee) = call.callee() else {
        return Ok(None);
    };
    let name = callee.name().unwrap_or_default();
    let args = call.args();
    // `pkg::f(...)` calls the function of the package (§26.3). A path with
    // more names calls a method on what the package declares.
    let packaged = qualified(callee.syntax())
        .filter(|_| callee.segments().count() == 2)
        .and_then(|(package, name)| scope.function(&[package, name]));
    if let Some(function) = packaged {
        record_call(
            function,
            args.as_ref(),
            call.syntax(),
            access,
            in_operand(operands, call.syntax()),
            calls,
        )?;
    } else if callee.segments().nth(1).is_some() {
        let access = path_access(callee.syntax(), access, scope);
        // A method that writes the string it is called on assigns to what
        // precedes it in the callee, as the left-hand side of an assignment
        // does (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15). Its name
        // alone tells it, whatever the type of the receiver is.
        // The methods that write a dynamic array or a queue are told the same
        // way (§7.5, §7.10.2, §7.10.3), so a `const` array is not modified.
        let method = dotted_method_name(&callee);
        let writes = method.as_ref().and_then(writing_method).is_some()
            || method.as_ref().is_some_and(|name| {
                name.first_token_text()
                    .is_some_and(|text| ArrayMethod::writes_name(identifier_key(text)))
            });
        // The operand of a type query is not evaluated, so a writing method
        // named there stays a names-only lookup.
        let (access, select) = match access {
            _ if !writes || access == Access::Names => (access, site.select_access(access)),
            Access::UntakenRead | Access::UntakenIndex => (Access::Write, Access::UntakenIndex),
            _ => (Access::Write, site.select_access(Access::Write)),
        };
        if !site.names_checked() {
            errors.record(check_path(
                callee.syntax(),
                access,
                locals,
                scope,
                matches!(site, WalkSite::Expression(_)),
            ));
        }
        // Receiver selects have the same restrictions as an ordinary path.
        pending.extend(callee.selects().map(|node| Visit::Node(node, select)));
        // An array iterator is a declaration. Visit its expression in its
        // own scope and leave malformed arguments to the method check.
        if let Some(expression) = iterator_expression(call.syntax()) {
            return Ok(IteratorClause::of(expression, args.as_ref()));
        }
    } else if callee.is_system() {
        // The name is checked whether or not the statement runs. A constant
        // value is required of a call tree that is not run; a body that is
        // about to run is read by the evaluator, which reports a statement
        // where the call reaches it.
        let values = calls.is_some() && !site.names_checked();
        check_system_call(name, call.syntax().text_range(), access, values)?;
    } else {
        let binding = local(locals, name);
        let function = match binding {
            None | Some(Local::FunctionResult) => scope.function(&[name]),
            Some(_) => None,
        }
        .ok_or_else(|| {
            let message = if binding.is_some() || scope.constant_name(name) != ConstantName::Other {
                not_a_function(name)
            } else {
                format!("`{name}` is not a function this scope knows")
            };
            (callee.syntax().text_range(), message)
        })?;
        record_call(
            function,
            args.as_ref(),
            call.syntax(),
            access,
            in_operand(operands, call.syntax()),
            calls,
        )?;
    }

    let type_query = is_type_query(&callee);
    for (index, arg) in args.iter().flat_map(ast::ArgList::args).enumerate() {
        let needs_value = !matches!(access, Access::UntakenRead | Access::UntakenIndex)
            && site.skipped_reads().is_some_and(|(reads, path)| {
                reads.needs_query_value(path, arg.syntax(), access.reads_value())
            });
        let operand = if type_query && index == 0 && !needs_value {
            operands.push(arg.syntax().text_range());
            Access::Names
        } else {
            access
        };
        pending.push(Visit::Node(arg.syntax().clone(), operand));
    }
    Ok(None)
}

/// Whether a path ends in the name of a method that writes a dynamic array,
/// a queue or an associative array, as `q.delete` does (IEEE 1800-2017
/// §7.5.3, §7.9.2, §7.10.2). Its name alone tells it.
fn writes_array_by_name(path: &SyntaxNode) -> bool {
    dotted_method_name(&ast::PathExpr::from_syntax(path.clone())).is_some_and(|name| {
        name.first_token_text()
            .is_some_and(|text| ArrayMethod::writes_name(identifier_key(text)))
    })
}

/// The function a statement calls by its name alone, `f;` or `void'(f);`,
/// with the path that names it: one name, with no select, that is no local of the body.
fn function_called_by_name(
    node: &SyntaxNode,
    locals: &[(String, Local)],
    scope: &dyn Resolver,
) -> Result<Option<(ast::FunctionDecl, SyntaxNode)>, BodyError> {
    if !node.language().is_systemverilog() {
        return Ok(None);
    }
    let path = if node.kind() == EXPR_STMT {
        match body_rules::void_operand(&ast::ExprStmt::from_syntax(node.clone()))
            .map_err(|error| BodyError::Invalid(error.range, error.message))?
        {
            Some(ast::ExprKind::Path(path)) => Some(path),
            _ => None,
        }
    } else {
        node.child_node(PATH_EXPR).and_then(ast::PathExpr::cast)
    };
    let Some(path) = path else { return Ok(None) };
    let Some(name) = path.name() else {
        return Ok(None);
    };
    if path.segments().nth(1).is_some() || path.selects().next().is_some() {
        return Ok(None);
    }
    Ok(match local(locals, name) {
        None | Some(Local::FunctionResult) => scope
            .function(&[name])
            .map(|function| (function, path.syntax().clone())),
        Some(_) => None,
    })
}

fn record_call(
    function: ast::FunctionDecl,
    args: Option<&ast::ArgList>,
    node: &SyntaxNode,
    access: Access,
    queried: bool,
    calls: Option<&mut Vec<ReferencedCall>>,
) -> Result<(), BodyError> {
    let ports: Vec<_> = function.ports().collect();
    let actuals = match_arguments(
        function.name().unwrap_or_default(),
        &ports,
        args,
        node.text_range(),
    )?;
    if let Some(calls) = calls {
        let defaults = ports
            .iter()
            .zip(actuals)
            .enumerate()
            .filter_map(|(index, (port, actual))| {
                if actual.is_none() {
                    Some((index, port.default_value()?))
                } else {
                    None
                }
            })
            .collect();
        calls.push(ReferencedCall {
            function,
            node: node.clone(),
            defaults,
            access,
            queried,
        });
    }
    Ok(())
}

/// Checks a system function a statement names, at `range`. Its name shall
/// resolve whether or not the statement runs (IEEE 1800-2017 §5.6.3). Its
/// value shall be constant only where one is read, and only of a call tree
/// that is not run (`values`), which reads every statement for one; a type
/// query reads a runtime function's declared type.
fn check_system_call(
    name: &str,
    range: TextRange,
    access: Access,
    values: bool,
) -> Result<(), BodyError> {
    let function = crate::typing::system::constant_function(name)
        .map_err(|message| BodyError::Invalid(range, message))?;
    if values && access.reads_value() && function.is_none() {
        return Err(BodyError::Invalid(
            range,
            format!("`{name}` is not a constant system function"),
        ));
    }
    Ok(())
}

/// Checks the path of an expression: the name of a system function, or the
/// first name of any other path.
fn check_named(
    path: &ast::PathExpr,
    access: Access,
    locals: &[(String, Local)],
    scope: &dyn Resolver,
    at_site: bool,
    values: bool,
) -> Result<(), BodyError> {
    if path.is_system() {
        // A bare system function follows the same rules as a call with
        // parentheses. Only the evaluator needs its value in a body it runs.
        let name = path.name().unwrap_or_default();
        check_system_call(name, path.syntax().text_range(), access, values)
    } else {
        check_path(path.syntax(), access, locals, scope, at_site)
    }
}

/// Checks the first name of a path for what the statement uses it for. A
/// select that follows is checked for the names in it, by the caller.
fn check_path(
    node: &SyntaxNode,
    access: Access,
    locals: &[(String, Local)],
    scope: &dyn Resolver,
    at_site: bool,
) -> Result<(), BodyError> {
    if let Some(checked) = check_packaged(node, access, scope) {
        return checked;
    }
    let Some(name) = node.child_text(PATH_NAME) else {
        return Ok(());
    };
    check_name(node, name, local(locals, name), access, scope, at_site)
}

/// [`check_path`] for a path that starts `pkg::name` (IEEE 1800-2017 §26.3),
/// which no name of the function or of the scope hides. `None` for any other
/// path, and where the scope knows no such package.
fn check_packaged(
    node: &SyntaxNode,
    access: Access,
    scope: &dyn Resolver,
) -> Option<Result<(), BodyError>> {
    let (package, name) = qualified(node)?;
    let range = node.text_range();
    if let Some(message) = scope.qualified_name_error(node) {
        return Some(Err(BodyError::Invalid(range, message)));
    }
    let written = || format!("{package}::{name}");
    Some(Err(match scope.lookup(&[package, name])? {
        _ if access == Access::Write => {
            BodyError::Invalid(range, super::invalid_target(&written()))
        }
        Binding::Function(_) => BodyError::Invalid(
            range,
            format!("`{}` names a function: call it with parentheses", written()),
        ),
        Binding::Value { ty, value: None } if access.reads_value() && ty != DataType::Error => {
            BodyError::VariableRead(range, crate::typing::expr::variable_read(&written()))
        }
        _ => return Some(Ok(())),
    }))
}

/// [`check_path`] for the name of a data type: it names a type, so a block
/// of the scope named the same is no declaration it reads, and the name is
/// the type the scope around declares, as Verilator 5.054 reads it. A type
/// query or a cast of the same name reads the block, as it reads the name
/// of a block as a value.
fn check_type_name(
    node: &SyntaxNode,
    access: Access,
    locals: &[(String, Local)],
    scope: &dyn Resolver,
    at_site: bool,
) -> Result<(), BodyError> {
    if let Some(checked) = check_packaged(node, access, scope) {
        return checked;
    }
    let Some(name) = node.child_text(PATH_NAME) else {
        return Ok(());
    };
    let bound = match local(locals, name) {
        Some(Local::Block { .. }) => None,
        other => other,
    };
    check_name(node, name, bound, access, scope, at_site)
}

fn check_name(
    node: &SyntaxNode,
    name: &str,
    local: Option<Local>,
    access: Access,
    scope: &dyn Resolver,
    at_site: bool,
) -> Result<(), BodyError> {
    if matches!(
        local,
        Some(Local::Variable | Local::Port(_) | Local::ConstVariable | Local::FunctionResult)
    ) {
        if let Some((range, message)) = super::value_selections(node, 1).find_map(Result::err) {
            return Err(BodyError::Invalid(range, message.into()));
        }
    }
    let hierarchical = node.child_nodes(PATH_NAME).nth(1).is_some();
    let message = if access == Access::Write {
        if local == Some(Local::ConstVariable) {
            format!("cannot assign to const variable `{name}`")
        } else if !matches!(
            local,
            Some(Local::Variable | Local::Port(_) | Local::FunctionResult)
        ) {
            // A member of a constant or of a variable of the scope is not
            // the function's to assign either; a name the scope does not
            // know is a hierarchical name.
            if hierarchical && scope.constant_name(name) == ConstantName::Other {
                "a constant function shall not assign a hierarchical name".into()
            } else {
                super::invalid_target(name)
            }
        } else {
            return Ok(());
        }
    } else if matches!(local, Some(Local::Block { .. })) {
        block_read(name)
    } else if local.is_some() {
        return Ok(());
    } else if let Some(message) = scope.reference_error(name, node.text_range()) {
        if message == crate::typing::expr::undetermined_parameter_read(name) {
            let at = crate::typing::expr::path_name_range(node);
            return Err(BodyError::UndeterminedRead(at, message));
        }
        message
    } else {
        match scope.constant_name_at(name, node.text_range()) {
            ConstantName::Variable if access.reads_value() => {
                if enum_type_query(node, name, scope) {
                    return Ok(());
                }
                return Err(BodyError::VariableRead(
                    node.text_range(),
                    crate::typing::expr::variable_read(name),
                ));
            }
            ConstantName::Specparam if access.reads_value() => {
                crate::typing::expr::specparam_read(name)
            }
            ConstantName::Other if hierarchical => {
                // A hierarchical name in an argument at the site of the call
                // is no read of the function. Where the scope knows the
                // hierarchy, the evaluator reports the name where it stands,
                // as it does whether or not the arm is taken.
                if at_site && scope.is_hierarchical_receiver(identifier_key(name)) {
                    return Ok(());
                }
                "a constant function shall not read a hierarchical name".into()
            }
            ConstantName::Other if scope.function(&[name]).is_some() => {
                format!("`{name}` names a function: call it with parentheses")
            }
            ConstantName::Other => scope
                .non_value_error(name)
                .unwrap_or_else(|| format!("`{name}` is not a name this scope knows")),
            _ => return Ok(()),
        }
    };
    Err(BodyError::Invalid(node.text_range(), message))
}

/// Whether a free variable is the receiver of an enum query that uses
/// only its declared type. Follow declared member and element types without
/// evaluating indices: an index may name a local of the function that has
/// not been executed yet. A struct member named `num` is still a value read.
fn enum_type_query(node: &SyntaxNode, root: &str, scope: &dyn Resolver) -> bool {
    let path = ast::PathExpr::from_syntax(node.clone());
    let Some(method) = dotted_method_name(&path) else {
        return false;
    };
    if EnumMethod::type_query(identifier_key(
        method.first_token_text().unwrap_or_default(),
    ))
    .is_none()
    {
        return false;
    }
    let Some(Binding::Value { mut ty, .. }) = scope.lookup_type(&[root]) else {
        return false;
    };
    for step in super::value_selections(node, 1) {
        let Ok(step) = step else {
            return false;
        };
        if step == method {
            return matches!(ty, DataType::Enum(_));
        }
        ty = match (&ty, step.kind()) {
            (DataType::Struct(record), PATH_NAME) => {
                let Some(index) = record.member_index(step.first_token_text().unwrap_or_default())
                else {
                    return false;
                };
                record.members[index].ty.clone()
            }
            (DataType::Array(array), SELECT) if ast::exprs(&step).count() == 1 => {
                array.element_type()
            }
            (DataType::PackedArray(array), SELECT) => match ast::exprs(&step).count() {
                1 => array.row(),
                // A packed part-select changes the bounds, retaining the
                // dimension and its element type.
                2 => continue,
                _ => return false,
            },
            _ => return false,
        };
    }
    false
}

/// Place the actual arguments of the list `args`, as the call writes it, in
/// declaration order: `None` for a call that writes no list, `f;`. An empty
/// slot may use the corresponding formal's default when the call is bound.
/// A comma that ends the list is a positional argument the call leaves out
/// after its last one, and counts as one (IEEE 1800-2017 A.6.10); the list
/// holds it as a token with no argument of its own, so the two are read
/// here together.
pub(super) fn match_arguments(
    name: &str,
    ports: &[ast::TfPort],
    args: Option<&ast::ArgList>,
    range: TextRange,
) -> Result<Vec<Option<ast::Arg>>, (TextRange, String)> {
    let required = ports
        .iter()
        .filter(|port| port.default_value().is_none())
        .count();
    let trailing_comma = args.and_then(ast::ArgList::trailing_comma);
    let args: Vec<ast::Arg> = args.map(|list| list.args().collect()).unwrap_or_default();
    let count = args.len() + usize::from(trailing_comma.is_some());
    let arguments = |count: usize| {
        if required == ports.len() {
            format!("{count} argument{}", if count == 1 { "" } else { "s" })
        } else {
            format!("{required} to {count} arguments")
        }
    };
    if count < required || count > ports.len() {
        return Err((
            range,
            if count > ports.len() {
                format!(
                    "`{name}` takes at most {} argument{}",
                    ports.len(),
                    if ports.len() == 1 { "" } else { "s" }
                )
            } else {
                format!("`{name}` takes {}, not {}", arguments(ports.len()), count)
            },
        ));
    }
    let mut actuals: Vec<Option<ast::Arg>> = vec![None; ports.len()];
    let mut named = false;
    for (index, argument) in args.into_iter().enumerate() {
        let at = argument.syntax().text_range();
        let index = if let Some(port_name) = argument.name() {
            named = true;
            let Some(index) = ports.iter().position(|port| {
                port.name().map(identifier_key) == Some(identifier_key(port_name))
            }) else {
                return Err((at, format!("`{name}` has no argument named `{port_name}`")));
            };
            index
        } else if named {
            return Err((
                at,
                "a positional argument cannot follow a named argument".into(),
            ));
        } else {
            index
        };
        if actuals[index].replace(argument).is_some() {
            return Err((
                at,
                format!(
                    "the argument `{}` of `{name}` is supplied twice",
                    ports[index].name().unwrap_or_default()
                ),
            ));
        }
    }
    // The slot after the last positional argument is left out, and takes
    // the default of its port below; after a named argument, the comma is
    // a positional argument where none may stand.
    if let Some(comma) = trailing_comma.filter(|_| named) {
        return Err((
            comma.text_range(),
            "a positional argument cannot follow a named argument".into(),
        ));
    }
    for (port, actual) in ports.iter().zip(&mut actuals) {
        *actual = actual.take().filter(|argument| match argument.expr() {
            None => false,
            Some(ast::Expr::Node(ast::ExprKind::Paren(paren))) => paren.inner().is_some(),
            Some(_) => true,
        });
        if actual.is_none() && port.default_value().is_none() {
            let port_name = port.name().unwrap_or_default();
            return Err((
                range,
                format!("the argument `{port_name}` of `{name}` has no default value"),
            ));
        }
    }
    Ok(actuals)
}
