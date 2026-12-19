//! Declaration checks that apply even when a constant call skips a statement.

use std::collections::HashMap;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxKind::*, SyntaxNode};

use crate::typing::data_type::DataType;
use crate::typing::methods::{dotted_method_name, writing_method, ArrayMethod, EnumMethod};
use crate::typing::scope::{identifier_key, Binding, ConstantName, Resolver};

pub(super) enum BodyError {
    Invalid(TextRange, String),
    VariableRead(TextRange, String),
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
    FunctionResult,
    Block(TextRange),
}

/// What a statement uses a name for, which decides what the name needs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    /// A value is read, so a variable of the scope is an error.
    Read,
    /// A name shall resolve and need not have a constant value: a type
    /// reference, or a select of a path, whose index has a value only where
    /// the statement runs.
    Names,
    /// A select of a path outside a type query. Its names need no constant
    /// value, as with `Names`, but a method in it that writes still writes,
    /// where the statement runs, so a `const` variable it names is an error.
    Index,
    /// A value is assigned.
    Write,
}

enum Visit {
    Node(SyntaxNode, Access),
    Declare(String, Local),
    LeaveScope(usize),
}

/// A statically referenced call and the defaults it uses.
struct ReferencedCall {
    function: ast::FunctionDecl,
    range: TextRange,
    defaults: Vec<SyntaxNode>,
    access: Access,
}

/// Each disable statement and the enclosing block it exits.
pub(super) type DisableTargets = HashMap<TextRange, TextRange>;

pub(super) fn body(
    function: &ast::FunctionDecl,
    scope: &dyn Resolver,
) -> Result<DisableTargets, BodyError> {
    function_body(function, scope, None)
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

/// Check the calls in an untaken expression, including their transitively
/// referenced bodies and any defaults they use, without running a body.
/// Each function is visited once, even through mutual recursion.
pub(super) fn call_tree(
    call: &ast::Call,
    site: &dyn Resolver,
) -> Result<Vec<ast::FunctionDecl>, BodyError> {
    let declaring_scope = site.declaring_scope().unwrap_or(site);
    let mut calls = Vec::new();
    walk(
        vec![Visit::Node(call.syntax().clone(), Access::Read)],
        Vec::new(),
        site,
        Some(&mut calls),
    )?;
    let mut pending: Vec<_> = calls.into_iter().map(|call| (call, site)).collect();
    let mut checked = Vec::new();
    let mut functions = Vec::new();
    let mut checked_defaults = Vec::new();
    while let Some((call, scope)) = pending.pop() {
        let mut callees = Vec::new();
        if !checked.contains(call.function.syntax()) {
            scope
                .enter_constant_function(&call.function)
                .map_err(|message| BodyError::Invalid(call.range, message.into()))?;
            checked.push(call.function.syntax().clone());
            functions.push(call.function.clone());
            ports(&call.function)?;
            function_body(&call.function, declaring_scope, Some(&mut callees))?;
        }
        for default in call.defaults {
            let key = (default.clone(), call.access);
            if !checked_defaults.contains(&key) {
                checked_defaults.push(key);
                walk(
                    vec![Visit::Node(default, call.access)],
                    Vec::new(),
                    declaring_scope,
                    Some(&mut callees),
                )?;
            }
        }
        pending.extend(callees.into_iter().map(|callee| (callee, declaring_scope)));
    }
    Ok(functions)
}

fn function_body(
    function: &ast::FunctionDecl,
    scope: &dyn Resolver,
    calls: Option<&mut Vec<ReferencedCall>>,
) -> Result<DisableTargets, BodyError> {
    let mut locals: Vec<_> = function
        .ports()
        .filter_map(|port| port.name().map(|s| (s.to_owned(), Local::Variable)))
        .collect();
    if let Some(name) = function.name() {
        locals.push((name.to_owned(), Local::FunctionResult));
    }
    // Walk in declaration order, including both arms of a branch. Keep the
    // traversal off the call stack for long expressions.
    let mut pending: Vec<_> = function
        .syntax()
        .children()
        .filter(|n| matches!(n.kind(), BLOCK_ITEM | STMT))
        .map(|node| Visit::Node(node, Access::Read))
        .collect();
    pending.reverse();
    walk(pending, locals, scope, calls)
}

fn walk(
    mut pending: Vec<Visit>,
    mut locals: Vec<(String, Local)>,
    scope: &dyn Resolver,
    mut calls: Option<&mut Vec<ReferencedCall>>,
) -> Result<DisableTargets, BodyError> {
    let mut disable_targets = DisableTargets::new();
    while let Some(visit) = pending.pop() {
        let (node, access) = match visit {
            Visit::Node(node, access) => (node, access),
            Visit::Declare(name, kind) => {
                locals.push((name, kind));
                continue;
            }
            Visit::LeaveScope(count) => {
                locals.truncate(count);
                continue;
            }
        };
        let message = match node.kind() {
            DELAY_CONTROL | EVENT_CONTROL | CYCLE_DELAY => {
                Some("a timing control in a constant function")
            }
            WAIT_STMT | WAIT_ORDER_STMT => Some("a wait in a constant function"),
            NONBLOCKING_ASSIGN => Some("a nonblocking assignment in a constant function"),
            PAR_BLOCK => Some("a parallel block in a constant function"),
            EVENT_TRIGGER => Some("an event trigger in a constant function"),
            PROCD_ASSIGN => Some("a procedural continuous assignment in a constant function"),
            _ => None,
        };
        if let Some(message) = message {
            return Err(BodyError::Invalid(node.text_range(), message.into()));
        }
        match node.kind() {
            SEQ_BLOCK => {
                pending.push(Visit::LeaveScope(locals.len()));
                if let Some(name) = node.child_text(NAME) {
                    locals.push((name.to_owned(), Local::Block(node.text_range())));
                }
            }
            FOR_STMT | FOREACH_STMT | ENUM_DECL => pending.push(Visit::LeaveScope(locals.len())),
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
            PATH_EXPR => {
                let path = ast::PathExpr::from_syntax(node.clone());
                if calls.is_some() && path.is_system() {
                    // A system call names no declaration, and a call tree
                    // that is not run reads it for a value.
                    check_system_call(
                        path.name().unwrap_or_default(),
                        path.syntax().text_range(),
                        access,
                        true,
                    )?;
                } else {
                    check_path(&node, access, &locals, scope)?;
                }
            }
            LVALUE => {
                if let Some(path) = node.child_node(PATH_EXPR) {
                    check_path(&path, Access::Write, &locals, scope)?;
                }
            }
            _ => {}
        }
        let start = pending.len();
        match node.kind() {
            TYPE_EXPR => pending.extend(
                node.children()
                    .map(|child| Visit::Node(child, Access::Names)),
            ),
            PATH_EXPR => {
                // The selects of a path are checked for the names in them.
                // The value of an index is required only where the statement
                // runs, which the evaluator checks. A write in an index is
                // checked unless a type query leaves the path unevaluated.
                pending.extend(node.children().map(|child| {
                    let access = if child.kind() == SELECT {
                        select_access(access)
                    } else {
                        access
                    };
                    Visit::Node(child, access)
                }))
            }
            FOREACH_STMT => {
                // The loop variables are variables of the body alone. Visits
                // pushed here run in the order pushed, all before the body
                // and all before the scope they opened is left.
                let foreach = ast::ForeachStmt::from_syntax(node.clone());
                let mut names: Vec<String> = Vec::new();
                for variable in super::loop_variable_slots(foreach.syntax())
                    .into_iter()
                    .flatten()
                {
                    let name = variable.text().to_owned();
                    if names
                        .iter()
                        .any(|seen| identifier_key(seen) == identifier_key(&name))
                    {
                        return Err(BodyError::Invalid(
                            variable.text_range(),
                            format!("`{name}` is declared twice in the header of this `foreach`"),
                        ));
                    }
                    names.push(name);
                }
                pending.extend(
                    names
                        .into_iter()
                        .map(|name| Visit::Declare(name, Local::Variable)),
                );
                pending.extend(node.children().map(|child| Visit::Node(child, access)));
            }
            CALL => call_children(
                ast::Call::from_syntax(node),
                access,
                &locals,
                scope,
                &mut pending,
                calls.as_deref_mut(),
            )?,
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
            VAR_DECL | PARAM_DECL => {
                let kind = match ast::VarDecl::cast(node.clone()) {
                    Some(decl) if decl.is_const() => Local::ConstVariable,
                    Some(_) => Local::Variable,
                    None => Local::ConstantOrType,
                };
                for child in node.children() {
                    if matches!(child.kind(), DECL_ITEM | PARAM_ASSIGN) {
                        if let Some(name) = child.child_text(NAME) {
                            pending.push(Visit::Declare(name.to_owned(), kind));
                        }
                    }
                    pending.push(Visit::Node(child, access));
                }
            }
            _ => {
                pending.extend(node.children().map(|child| Visit::Node(child, access)));
                // Enum initializers see earlier literals. Only a typedef that
                // defines the enum also declares those literals in this scope.
                if node.kind() == TYPEDEF_DECL {
                    let decl = ast::TypedefDecl::from_syntax(node.clone());
                    if let Some(enumeration) = decl.data_type().and_then(|ty| ty.enum_decl()) {
                        for literal in enumeration.names() {
                            if let Some(name) = literal.name() {
                                pending
                                    .push(Visit::Declare(name.to_owned(), Local::ConstantOrType));
                            }
                        }
                    }
                }
                if matches!(node.kind(), TYPEDEF_DECL | ENUM_NAME) {
                    if let Some(name) = node.child_text(NAME) {
                        pending.push(Visit::Declare(name.to_owned(), Local::ConstantOrType));
                    }
                }
            }
        }
        pending[start..].reverse();
    }
    Ok(disable_targets)
}

/// The names a function declares in a scope nested in its body: a block, a
/// loop or a `foreach`. A name there can shadow one of the function's own.
pub(super) fn nested_names(function: &ast::FunctionDecl) -> Vec<String> {
    let mut names = Vec::new();
    for scope in function
        .syntax()
        .descendants()
        .filter(|node| matches!(node.kind(), SEQ_BLOCK | FOR_STMT | FOREACH_STMT))
    {
        for node in scope.descendants() {
            if matches!(
                node.kind(),
                DECL_ITEM | PARAM_ASSIGN | TYPEDEF_DECL | ENUM_NAME
            ) {
                if let Some(name) = node.child_text(NAME) {
                    names.push(identifier_key(name).to_owned());
                }
            }
        }
        if scope.kind() == FOREACH_STMT {
            names.extend(
                super::loop_variable_slots(&scope)
                    .into_iter()
                    .flatten()
                    .map(|variable| identifier_key(variable.text()).to_owned()),
            );
        }
    }
    names
}

/// The outermost expressions of a body that a type-only read can check: those
/// that name nothing declared in a nested scope and hold no assignment
/// pattern, `new` or type, whose type the context decides.
pub(super) fn body_expressions(function: &ast::FunctionDecl, nested: &[String]) -> Vec<SyntaxNode> {
    let mut roots = Vec::new();
    let mut pending: Vec<SyntaxNode> = function
        .syntax()
        .children()
        .filter(|n| matches!(n.kind(), BLOCK_ITEM | STMT))
        .collect();
    while let Some(node) = pending.pop() {
        if matches!(node.kind(), TF_PORT | ATTRIBUTE | TYPE_EXPR | TYPEDEF_DECL) {
            continue;
        }
        if ast::is_expr(&node) {
            let held = std::iter::once(node.clone())
                .chain(node.descendants())
                .any(|inner| {
                    matches!(
                        inner.kind(),
                        ASSIGN_PATTERN | TYPE_EXPR | PATTERN_ITEM | NEW_EXPR
                    ) || (inner.kind() == PATH_EXPR
                        && inner
                            .child_text(PATH_NAME)
                            .is_some_and(|name| nested.iter().any(|n| n == identifier_key(name))))
                });
            if !held {
                roots.push(node);
            }
            continue;
        }
        pending.extend(node.children());
    }
    roots.reverse();
    roots
}

/// The assignments `lvalue = new [ size ] ...` of a body whose two sides name
/// nothing declared in a nested scope: the left-hand side gives the `new` its
/// target (IEEE 1800-2017 §7.5.1), so a type-only read can check a
/// constructor in a branch a call does not take.
pub(super) fn new_assignments(
    function: &ast::FunctionDecl,
    nested: &[String],
) -> Vec<(SyntaxNode, SyntaxNode)> {
    let names_nested = |node: &SyntaxNode| {
        std::iter::once(node.clone())
            .chain(node.descendants())
            .any(|inner| {
                matches!(inner.kind(), ASSIGN_PATTERN | TYPE_EXPR | PATTERN_ITEM)
                    || (inner.kind() == PATH_EXPR
                        && inner
                            .child_text(PATH_NAME)
                            .is_some_and(|name| nested.iter().any(|n| n == identifier_key(name))))
            })
    };
    let mut found = Vec::new();
    for assignment in function
        .syntax()
        .descendants()
        .filter_map(ast::BlockingAssign::cast)
    {
        // A compound assignment does not give `new` a target.
        let compound = assignment
            .syntax()
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .any(|token| token.kind().compound_assignment_operator().is_some());
        let (Some(lvalue), Some(mut value)) = (assignment.lvalue(), assignment.value()) else {
            continue;
        };
        // Through the wrapper node of an expression and grouping parentheses.
        let outer = value.clone();
        loop {
            let inner = if value.kind() == PAREN_EXPR {
                ast::ParenExpr::from_syntax(value.clone()).inner()
            } else if value.kind() == EXPR && value.children().count() == 1 {
                value.children().next()
            } else {
                None
            };
            let Some(inner) = inner else { break };
            value = inner;
        }
        // The left-hand side is wrapped in a node of its own.
        let lvalue = lvalue.syntax().clone();
        let lvalue = if ast::is_expr(&lvalue) {
            lvalue
        } else {
            match lvalue.children().find(ast::is_expr) {
                Some(inner) => inner,
                None => continue,
            }
        };
        if compound || value.kind() != NEW_EXPR || names_nested(&lvalue) || names_nested(&outer) {
            continue;
        }
        found.push((lvalue, outer));
    }
    found
}

/// Resolve the first name lexically. Any remaining names must descend
/// through named blocks enclosing this statement in the same function.
fn disable_target(path: &ast::PathExpr, locals: &[(String, Local)]) -> Option<TextRange> {
    let mut segments = path.segments();
    let first = segments.next()?;
    let index = locals
        .iter()
        .rposition(|(name, _)| identifier_key(name) == identifier_key(&first))?;
    let Local::Block(mut target) = locals[index].1 else {
        return None;
    };
    let mut nested = locals[index + 1..]
        .iter()
        .filter_map(|(name, local)| match local {
            Local::Block(range) => Some((name, *range)),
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

/// The access of a select of a path: its names only, in the operand of a type
/// query, which is not evaluated, and otherwise an index that is evaluated
/// where the statement runs.
fn select_access(path: Access) -> Access {
    if path == Access::Names {
        Access::Names
    } else {
        Access::Index
    }
}

fn local(locals: &[(String, Local)], name: &str) -> Option<Local> {
    locals
        .iter()
        .rev()
        .find(|(bound, _)| identifier_key(bound) == identifier_key(name))
        .map(|(_, kind)| *kind)
}

fn call_children(
    call: ast::Call,
    access: Access,
    locals: &[(String, Local)],
    scope: &dyn Resolver,
    pending: &mut Vec<Visit>,
    calls: Option<&mut Vec<ReferencedCall>>,
) -> Result<(), BodyError> {
    let Some(callee) = call.callee() else {
        return Ok(());
    };
    let name = callee.name().unwrap_or_default();
    let args = super::Evaluator::arguments(&call);
    if callee.segments().nth(1).is_some() {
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
        let access = if writes && access != Access::Names {
            Access::Write
        } else {
            access
        };
        check_path(callee.syntax(), access, locals, scope)?;
        // A name in an index of the receiver is checked even when the branch
        // is not run; the value of the index is required only where the
        // statement runs.
        pending.extend(
            callee
                .selects()
                .map(|node| Visit::Node(node, select_access(access))),
        );
    } else if callee.is_system() {
        // The name is checked whether or not the statement runs. A constant
        // value is required of a call tree that is not run; a body that is
        // about to run is read by the evaluator, which reports a statement
        // where the call reaches it.
        check_system_call(name, call.syntax().text_range(), access, calls.is_some())?;
    } else {
        let binding = local(locals, name);
        let function = match binding {
            None | Some(Local::FunctionResult) => scope.function(&[name]),
            Some(_) => None,
        }
        .ok_or_else(|| {
            let message = if binding.is_some() || scope.constant_name(name) != ConstantName::Other {
                format!("`{name}` names a declaration that is not a function")
            } else {
                format!("`{name}` is not a function this scope knows")
            };
            (callee.syntax().text_range(), message)
        })?;
        let ports: Vec<_> = function.ports().collect();
        let actuals = match_arguments(name, &ports, &args, call.syntax().text_range())?;
        if let Some(calls) = calls {
            let defaults = ports
                .iter()
                .zip(actuals)
                .filter_map(|(port, actual)| {
                    if actual.is_none() {
                        port.default_value()
                    } else {
                        None
                    }
                })
                .collect();
            calls.push(ReferencedCall {
                function,
                range: call.syntax().text_range(),
                defaults,
                access,
            });
        }
    }

    let type_query = callee.is_system()
        && name
            .strip_prefix('$')
            .is_some_and(|name| name == "bits" || crate::typing::system::is_array_query(name));
    for (index, arg) in args.into_iter().enumerate() {
        let operand = if type_query && index == 0 {
            Access::Names
        } else {
            access
        };
        pending.push(Visit::Node(arg.syntax().clone(), operand));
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
    if values && access == Access::Read && function.is_none() {
        return Err(BodyError::Invalid(
            range,
            format!("`{name}` is not a constant system function"),
        ));
    }
    Ok(())
}

/// Checks the first name of a path for what the statement uses it for. A
/// select that follows is checked for the names in it, by the caller.
fn check_path(
    node: &SyntaxNode,
    access: Access,
    locals: &[(String, Local)],
    scope: &dyn Resolver,
) -> Result<(), BodyError> {
    let Some(name) = node.child_text(PATH_NAME) else {
        return Ok(());
    };
    let local = local(locals, name);
    if matches!(
        local,
        Some(Local::Variable | Local::ConstVariable | Local::FunctionResult)
    ) {
        if let Some((range, message)) = super::value_selections(node, 1).find_map(Result::err) {
            return Err(BodyError::Invalid(range, message.into()));
        }
    }
    let hierarchical = node.child_nodes(PATH_NAME).nth(1).is_some();
    let message = if access == Access::Write {
        if local == Some(Local::ConstVariable) {
            format!("cannot assign to const variable `{name}`")
        } else if !matches!(local, Some(Local::Variable | Local::FunctionResult)) {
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
    } else if matches!(local, Some(Local::Block(_))) {
        format!("`{name}` names a block, not a value")
    } else if local.is_some() {
        return Ok(());
    } else if let Some(message) = scope.reference_error(name, node.text_range()) {
        message
    } else {
        match scope.constant_name(name) {
            ConstantName::Variable if access == Access::Read => {
                if enum_type_query(node, name, scope) {
                    return Ok(());
                }
                return Err(BodyError::VariableRead(
                    node.text_range(),
                    crate::typing::expr::variable_read(name),
                ));
            }
            ConstantName::Specparam if access == Access::Read => {
                crate::typing::expr::specparam_read(name)
            }
            ConstantName::Other if hierarchical => {
                "a constant function shall not read a hierarchical name".into()
            }
            ConstantName::Other if scope.function(&[name]).is_some() => {
                format!("`{name}` names a function: call it with parentheses")
            }
            ConstantName::Other => format!("`{name}` is not a name this scope knows"),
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

/// Place actual arguments in declaration order. An empty slot may
/// use the corresponding formal's default when the call is bound.
pub(super) fn match_arguments<'a>(
    name: &str,
    ports: &[ast::TfPort],
    args: &'a [ast::Arg],
    range: TextRange,
) -> Result<Vec<Option<&'a ast::Arg>>, (TextRange, String)> {
    let required = ports
        .iter()
        .filter(|port| port.default_value().is_none())
        .count();
    let arguments = |count: usize| {
        if required == ports.len() {
            format!("{count} argument{}", if count == 1 { "" } else { "s" })
        } else {
            format!("{required} to {count} arguments")
        }
    };
    if args.len() < required || args.len() > ports.len() {
        return Err((
            range,
            if args.len() > ports.len() {
                format!(
                    "`{name}` takes at most {} argument{}",
                    ports.len(),
                    if ports.len() == 1 { "" } else { "s" }
                )
            } else {
                format!(
                    "`{name}` takes {}, not {}",
                    arguments(ports.len()),
                    args.len()
                )
            },
        ));
    }
    let mut actuals = vec![None; ports.len()];
    let mut named = false;
    for (index, argument) in args.iter().enumerate() {
        let index = if let Some(port_name) = argument.name() {
            named = true;
            let Some(index) = ports.iter().position(|port| {
                port.name().map(identifier_key) == Some(identifier_key(port_name))
            }) else {
                return Err((
                    argument.syntax().text_range(),
                    format!("`{name}` has no argument named `{port_name}`"),
                ));
            };
            index
        } else if named {
            return Err((
                argument.syntax().text_range(),
                "a positional argument cannot follow a named argument".into(),
            ));
        } else {
            index
        };
        if actuals[index].replace(argument).is_some() {
            return Err((
                argument.syntax().text_range(),
                format!(
                    "the argument `{}` of `{name}` is supplied twice",
                    ports[index].name().unwrap_or_default()
                ),
            ));
        }
    }
    for (port, actual) in ports.iter().zip(&mut actuals) {
        *actual = actual.filter(|argument| match argument.expr() {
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
