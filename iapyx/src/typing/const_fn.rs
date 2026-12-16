//! Constant functions: a function called where a constant is needed, run on
//! constant arguments while the design is elaborated (IEEE 1364-2005
//! §10.3.5; IEEE 1800-2017 §13.4).
//!
//! The body runs as a small straight-line program. Its variables are the
//! arguments, what the body declares and the function's own name, which
//! holds the result; nothing outside them is assigned, and a hierarchical
//! name is not read. Every statement and every pass of a loop costs a step
//! of a budget, so a loop that never ends is reported, not waited for.

use std::collections::BTreeMap;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::DataType;
use crate::typing::evaluator::{Context, Evaluated, Evaluator, SELF};
use crate::typing::expr::{integral_bits, signs_together};
use crate::typing::scope::{Binding, Resolver};
use crate::typing::time::TimeScale;
use crate::typing::value::Value;

/// What a statement leaves the function in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Next,
    Returned,
    Broken,
    Continued,
}

/// The variables of one call of a constant function.
struct Frame {
    /// The function's name, which holds its result.
    name: String,
    variables: BTreeMap<String, Binding>,
    shadowed: Vec<Vec<(String, Option<Binding>)>>,
}

/// The scope of a call: the frame's variables, above the scope where the
/// function was declared. One name is read in the frame; a path of several names is
/// not read at all (§10.3.5: no hierarchical reference).
struct Locals<'a> {
    parent: &'a dyn Resolver,
    variables: &'a BTreeMap<String, Binding>,
}

impl Resolver for Locals<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let [name] = path else {
            return None;
        };
        self.variables
            .get(*name)
            .cloned()
            .or_else(|| self.parent.lookup(path))
    }

    fn time_scale(&self) -> TimeScale {
        self.parent.time_scale()
    }

    fn is_constant_function(&self) -> bool {
        true
    }

    /// The function's own name is a variable of the frame; a call of it is
    /// still a call of the function.
    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        self.parent.function(path)
    }

    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        Some(self.parent.declaring_scope().unwrap_or(self.parent))
    }
}

/// What running a statement ended in: the flow, or `Err` when a diagnostic
/// was reported.
type Ran = Result<Flow, ()>;

/// Reports and fails.
fn fail(evaluator: &mut Evaluator<'_>, range: TextRange, message: impl Into<String>) -> Ran {
    evaluator.diags.error(range, message);
    Err(())
}

/// The initial value of a variable of a type: `x` in an integral type, NaN
/// in a real, nothing in an aggregate.
fn initial(ty: &DataType) -> Option<Value> {
    match ty.bit_width() {
        Some(width) => Some(Value::unknown(width, ty.sign().unwrap_or_default())),
        None if ty.is_real() => Some(Value::Real(f64::NAN)),
        None => None,
    }
}

/// Whether a value may be read as a condition.
fn readable_as_truth(ty: &DataType) -> bool {
    ty.is_integral() || ty.is_real() || *ty == DataType::String
}

/// Equality of two vectors of a case arm: every bit equal for `case`; for
/// `casez` a `z` on either side matches any bit; for `casex` an `x` does
/// too (IEEE 1364-2005 §9.5.1).
fn case_match(selector: &Vec4, candidate: &Vec4, x_wildcard: bool, z_wildcard: bool) -> bool {
    for i in 0..selector.width() {
        let (left, right) = (selector.bit(i), candidate.bit(i));
        let dont_care = |bit: Bit| bit == Bit::Z && z_wildcard || bit == Bit::X && x_wildcard;
        if left != right && !dont_care(left) && !dont_care(right) {
            return false;
        }
    }
    true
}

impl Evaluator<'_> {
    /// A call of a function the scope knows: its return type, and its value
    /// when the function runs to an end on constant arguments.
    pub(crate) fn call_function(
        &mut self,
        call: &ast::Call,
        function: &ast::FunctionDecl,
        want: bool,
    ) -> Evaluated {
        let node = call.syntax();
        let declaring_scope = self.scope.declaring_scope().unwrap_or(self.scope);
        let return_type = self
            .in_scope(declaring_scope)
            .function_return_type(function);
        if return_type == DataType::Error {
            return Self::poison();
        }
        let args = self.arguments(call);
        if !want {
            let mut valid = true;
            for argument in args.iter().filter(|argument| argument.expr().is_some()) {
                valid &= self.argument(argument, SELF, false).ty != DataType::Error;
            }
            return if valid {
                Evaluated::new(return_type, None)
            } else {
                Self::poison()
            };
        }
        let Some(name) = function.name().map(str::to_owned) else {
            return self.error(node.text_range(), "the function has no name");
        };
        if self.spendings.calls.get() >= self.options.max_call_depth {
            return self.error(
                node.text_range(),
                format!(
                    "constant functions call one another deeper than {} levels",
                    self.options.max_call_depth
                ),
            );
        }
        let Some(mut frame) = self.frame(function, &name, &args, node.text_range(), &return_type)
        else {
            return Evaluated::new(return_type, None);
        };
        self.spendings.calls.set(self.spendings.calls.get() + 1);
        let result = frame.run(self, function);
        self.spendings.calls.set(self.spendings.calls.get() - 1);
        Evaluated::new(return_type, result)
    }

    /// The frame of a call: the arguments bound to the function's ports,
    /// what the body declares and the function's name, each holding `x`
    /// until its initial value is read.
    fn frame(
        &mut self,
        function: &ast::FunctionDecl,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        return_type: &DataType,
    ) -> Option<Frame> {
        let ports: Vec<ast::TfPort> = function.ports().collect();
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
            self.diags.error(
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
            );
            return None;
        }
        let declaring_scope = self.scope.declaring_scope().unwrap_or(self.scope);
        let mut variables = BTreeMap::new();
        let mut initializers: Vec<(String, DataType, SyntaxNode)> = Vec::new();
        // What the body declares, by name: a port with no type of its own
        // has the type of its declaration in the body, as `input n;
        // integer n;` makes `n` an integer (IEEE 1364-2005 §10.2.1).
        let mut declared: BTreeMap<String, DataType> = BTreeMap::new();
        for item in function.items() {
            if let ast::Item::Var(decl) = ast::Item::from_node(item.clone()) {
                let mut signature = self.in_scope(declaring_scope);
                let ty = signature
                    .type_in(decl.syntax())
                    .unwrap_or_else(DataType::logic);
                for name in decl.names() {
                    if let Some(text) = name.name() {
                        declared.insert(text.to_owned(), signature.with_dimensions(&ty, &name));
                    }
                }
            }
        }
        // A port with no type of its own has the type of the port before it,
        // as `input int a, b` makes `b` an `int` too (IEEE 1800-2017 §13.3).
        let mut previous = None;
        for (index, port) in ports.iter().enumerate() {
            let Some(port_name) = port.name().map(str::to_owned) else {
                continue;
            };
            let own = self.in_scope(declaring_scope).type_in(port.syntax());
            let port_type = own
                .clone()
                .or_else(|| declared.get(&port_name).cloned())
                .or_else(|| previous.clone())
                .unwrap_or_else(DataType::logic);
            if own.is_some() {
                previous = own;
            }
            if port_type == DataType::Error {
                return None;
            }
            let value = match args.get(index).filter(|argument| argument.expr().is_some()) {
                Some(argument) => self
                    .argument(argument, Context::of_target(&port_type), true)
                    .value
                    .map(|value| value.convert_to(&port_type)),
                provided => match port.default_value() {
                    Some(default) => {
                        initializers.push((port_name.clone(), port_type.clone(), default));
                        initial(&port_type)
                    }
                    None if provided.is_some() => {
                        self.diags.error(
                            range,
                            format!("the argument `{port_name}` of `{name}` is empty"),
                        );
                        return None;
                    }
                    None => {
                        self.diags.error(
                            range,
                            format!(
                                "`{name}` takes {} argument{}, not {}",
                                ports.len(),
                                if ports.len() == 1 { "" } else { "s" },
                                args.len()
                            ),
                        );
                        return None;
                    }
                },
            };
            let Some(value) = value else {
                self.diags.error(
                    range,
                    format!("the argument `{port_name}` of `{name}` is not a constant"),
                );
                return None;
            };
            variables.insert(port_name, Binding::constant(port_type, value));
        }
        for item in function.items() {
            if let ast::Item::Var(decl) = ast::Item::from_node(item.clone()) {
                let mut signature = self.in_scope(declaring_scope);
                let ty = signature
                    .type_in(decl.syntax())
                    .unwrap_or_else(DataType::logic);
                if ty == DataType::Error {
                    return None;
                }
                for declared in decl.names() {
                    let Some(declared_name) = declared.name().map(str::to_owned) else {
                        continue;
                    };
                    let item_type = signature.with_dimensions(&ty, &declared);
                    // A port declared again in the body, as `input n;
                    // integer n;`, keeps the value of its argument.
                    let start = match variables
                        .get(&declared_name)
                        .and_then(|binding| binding.value().cloned())
                    {
                        Some(value) => value.convert_to(&item_type),
                        None => initial(&item_type).unwrap_or(Value::Real(f64::NAN)),
                    };
                    variables.insert(
                        declared_name.clone(),
                        Binding::constant(item_type.clone(), start),
                    );
                    if let Some(init) = declared.value() {
                        initializers.push((declared_name, item_type, init));
                    }
                }
            }
        }
        variables.insert(
            name.to_owned(),
            Binding::constant(
                return_type.clone(),
                initial(return_type).unwrap_or(Value::Real(f64::NAN)),
            ),
        );
        let mut frame = Frame {
            name: name.to_owned(),
            variables,
            shadowed: Vec::new(),
        };
        if frame.initialize(self, initializers).is_err() {
            return None;
        }
        Some(frame)
    }
}

impl Frame {
    /// Reads the initial values of the frame, each in the frame's own scope.
    fn initialize(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        initializers: Vec<(String, DataType, SyntaxNode)>,
    ) -> Ran {
        for (name, ty, expression) in initializers {
            let value = self.read(evaluator, |inner| inner.evaluate(&expression, Some(&ty)));
            let value = value.ok_or(())?;
            if let Some(Binding::Value { value: slot, .. }) = self.variables.get_mut(&name) {
                *slot = Some(value);
            }
        }
        Ok(Flow::Next)
    }

    /// Reads something with an evaluator over this frame.
    fn read<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        // The body reads its free names where the function was declared, not
        // among the locals of the function that called it.
        let declared_in = evaluator.scope.declaring_scope().unwrap_or(evaluator.scope);
        let locals = Locals {
            parent: declared_in,
            variables: &self.variables,
        };
        let mut inner = evaluator.in_scope(&locals);
        body(&mut inner)
    }

    /// The value of an expression of the body, read in the frame's scope,
    /// or `Err` when it is not a constant.
    fn value_of(
        &self,
        evaluator: &mut Evaluator<'_>,
        expression: &SyntaxNode,
        target: Option<&DataType>,
    ) -> Result<Value, ()> {
        self.read(evaluator, |inner| inner.evaluate(expression, target))
            .ok_or(())
    }

    /// The truth of a condition of the body: `None` when an unknown bit
    /// leaves it undecided, `Err` when it is not a constant.
    fn truth_of(
        &self,
        evaluator: &mut Evaluator<'_>,
        expression: &SyntaxNode,
    ) -> Result<Option<bool>, ()> {
        let (ty, value) = self.read(evaluator, |inner| {
            (inner.type_of(expression), inner.evaluate(expression, None))
        });
        if ty == DataType::Error {
            return Err(());
        }
        if !readable_as_truth(&ty) {
            return report(
                evaluator,
                expression.text_range(),
                format!("a condition shall be integral, real or a string, and this is a {ty}"),
            );
        }
        Ok(value.and_then(|value| value.truth()))
    }

    fn result(&self) -> Option<Value> {
        self.variables
            .get(&self.name)
            .and_then(|binding| binding.value().cloned())
    }

    /// Spends one step of the budget of the call.
    fn step(&self, evaluator: &mut Evaluator<'_>, range: TextRange) -> Ran {
        let steps = evaluator.spendings.steps.get() + 1;
        evaluator.spendings.steps.set(steps);
        if steps > evaluator.options.max_steps {
            fail(
                evaluator,
                range,
                format!(
                    "the constant function did not finish within {} statements",
                    evaluator.options.max_steps
                ),
            )
        } else {
            Ok(Flow::Next)
        }
    }

    fn run(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        function: &ast::FunctionDecl,
    ) -> Option<Value> {
        for statement in function.statements() {
            if self.execute(evaluator, &statement).ok()? != Flow::Next {
                break;
            }
        }
        self.result()
    }

    /// Ends the lifetime of block or loop declarations on every exit path.
    fn scoped(&mut self, body: impl FnOnce(&mut Self) -> Ran) -> Ran {
        self.shadowed.push(Vec::new());
        let result = body(self);
        for (name, previous) in self
            .shadowed
            .pop()
            .expect("an active scope")
            .into_iter()
            .rev()
        {
            match previous {
                Some(binding) => {
                    self.variables.insert(name, binding);
                }
                None => {
                    self.variables.remove(&name);
                }
            }
        }
        result
    }

    /// Declares what a block item of the body declares, and reads its
    /// initial value.
    fn declare(&mut self, evaluator: &mut Evaluator<'_>, item: &SyntaxNode) -> Ran {
        let declaration =
            ast::VarDecl::cast(item.clone()).or_else(|| match ast::Item::from_node(item.clone()) {
                ast::Item::Var(decl) => Some(decl),
                _ => None,
            });
        let Some(decl) = declaration else {
            return fail(
                evaluator,
                item.text_range(),
                "this block item is not a declaration of a variable",
            );
        };
        let ty = self
            .read(evaluator, |inner| inner.type_in(decl.syntax()))
            .unwrap_or_else(DataType::logic);
        if ty == DataType::Error {
            return Err(());
        }
        for declared in decl.names() {
            let Some(name) = declared.name().map(str::to_owned) else {
                continue;
            };
            let item_type = self.read(evaluator, |inner| inner.with_dimensions(&ty, &declared));
            let value = match declared.value() {
                Some(init) => self.value_of(evaluator, &init, Some(&item_type)),
                None => Ok(initial(&item_type).unwrap_or(Value::Real(f64::NAN))),
            };
            let previous = self
                .variables
                .insert(name.clone(), Binding::constant(item_type, value?));
            self.shadowed
                .last_mut()
                .expect("an active scope")
                .push((name, previous));
        }
        Ok(Flow::Next)
    }

    fn execute(&mut self, evaluator: &mut Evaluator<'_>, statement: &ast::Stmt) -> Ran {
        let range = statement.syntax().text_range();
        self.step(evaluator, range)?;
        match statement.kind() {
            ast::StmtKind::Null => Ok(Flow::Next),
            ast::StmtKind::Seq(block) => self.scoped(|frame| {
                for item in block.items() {
                    frame.declare(evaluator, &item)?;
                }
                for inner in block.statements() {
                    match frame.execute(evaluator, &inner)? {
                        Flow::Next => {}
                        other => return Ok(other),
                    }
                }
                Ok(Flow::Next)
            }),
            ast::StmtKind::If(statement) => {
                let Some(condition) = statement.condition() else {
                    return fail(evaluator, range, "`if` has no condition");
                };
                match self.truth_of(evaluator, &condition)? {
                    Some(true) => statement
                        .then_branch()
                        .map_or(Ok(Flow::Next), |branch| self.execute(evaluator, &branch)),
                    // A condition that is `false` or has an unknown bit is not
                    // true: the else branch runs (IEEE 1800-2017 §12.4).
                    Some(false) | None => statement
                        .else_branch()
                        .map_or(Ok(Flow::Next), |branch| self.execute(evaluator, &branch)),
                }
            }
            ast::StmtKind::Case(statement) => self.case(evaluator, statement, range),
            ast::StmtKind::For(statement) => {
                self.scoped(|frame| frame.for_loop(evaluator, statement, range))
            }
            ast::StmtKind::While(statement) => {
                let Some(condition) = statement.condition() else {
                    return fail(evaluator, range, "`while` has no condition");
                };
                loop {
                    match self.truth_of(evaluator, &condition)? {
                        Some(true) => {}
                        _ => break Ok(Flow::Next),
                    }
                    self.step(evaluator, range)?;
                    match self.body(evaluator, statement.body())? {
                        Flow::Broken => break Ok(Flow::Next),
                        Flow::Returned => break Ok(Flow::Returned),
                        Flow::Next | Flow::Continued => {}
                    }
                }
            }
            ast::StmtKind::DoWhile(statement) => loop {
                self.step(evaluator, range)?;
                match self.body(evaluator, statement.body())? {
                    Flow::Broken => break Ok(Flow::Next),
                    Flow::Returned => break Ok(Flow::Returned),
                    Flow::Next | Flow::Continued => {}
                }
                let Some(condition) = statement.condition() else {
                    return fail(evaluator, range, "`do` has no condition");
                };
                match self.truth_of(evaluator, &condition)? {
                    Some(true) => {}
                    _ => break Ok(Flow::Next),
                }
            },
            ast::StmtKind::Repeat(statement) => {
                let Some(count) = statement.count() else {
                    return fail(evaluator, range, "`repeat` has no count");
                };
                let count = self.value_of(evaluator, &count, None)?;
                let Some(count) = count.to_i128() else {
                    return fail(
                        evaluator,
                        range,
                        "the count of `repeat` shall be a known integer",
                    );
                };
                for _ in 0..count.max(0).min(i32::MAX as i128) {
                    self.step(evaluator, range)?;
                    match self.body(evaluator, statement.body())? {
                        Flow::Broken => break,
                        Flow::Returned => return Ok(Flow::Returned),
                        Flow::Next | Flow::Continued => {}
                    }
                }
                Ok(Flow::Next)
            }
            ast::StmtKind::Forever(statement) => loop {
                self.step(evaluator, range)?;
                match self.body(evaluator, statement.body())? {
                    Flow::Broken => break Ok(Flow::Next),
                    Flow::Returned => return Ok(Flow::Returned),
                    _ => {}
                }
            },
            ast::StmtKind::Blocking(assignment) => self.assign(evaluator, assignment, range),
            ast::StmtKind::IncDec(statement) => self.inc_dec(evaluator, statement),
            ast::StmtKind::Return(statement) => {
                if let Some(value) = statement.value() {
                    let ty = self
                        .variables
                        .get(&self.name)
                        .and_then(|binding| binding.ty().cloned())
                        .unwrap_or(DataType::Error);
                    let value = self.value_of(evaluator, &value, Some(&ty))?;
                    let name = self.name.clone();
                    self.store(&name, &[], value)?;
                }
                Ok(Flow::Returned)
            }
            ast::StmtKind::Break => Ok(Flow::Broken),
            ast::StmtKind::Continue => Ok(Flow::Continued),
            ast::StmtKind::Par(_) => {
                fail(evaluator, range, "a parallel block in a constant function")
            }
            ast::StmtKind::Nonblocking(_) => fail(
                evaluator,
                range,
                "a nonblocking assignment in a constant function",
            ),
            ast::StmtKind::Delay(_, _)
            | ast::StmtKind::Event(_, _)
            | ast::StmtKind::Cycle(_, _) => {
                fail(evaluator, range, "a timing control in a constant function")
            }
            ast::StmtKind::Wait(_) | ast::StmtKind::WaitOrder(_) => {
                fail(evaluator, range, "a wait in a constant function")
            }
            ast::StmtKind::Disable(_) => fail(evaluator, range, "`disable` in a constant function"),
            ast::StmtKind::Trigger(_) => {
                fail(evaluator, range, "an event trigger in a constant function")
            }
            ast::StmtKind::ProcdAssign(_) => fail(
                evaluator,
                range,
                "a procedural continuous assignment in a constant function",
            ),
            ast::StmtKind::Task(task) => {
                let name = task
                    .syntax()
                    .first_token_text()
                    .unwrap_or("a task")
                    .to_owned();
                fail(
                    evaluator,
                    range,
                    format!("a call of `{name}` in a constant function"),
                )
            }
            ast::StmtKind::Macro(_) => {
                evaluator
                    .diags
                    .unsupported(range, "a text macro in a constant function");
                Err(())
            }
            ast::StmtKind::Expr(_) => {
                evaluator
                    .diags
                    .unsupported(range, "an expression as a statement of a constant function");
                Err(())
            }
            ast::StmtKind::Foreach(_) => {
                evaluator
                    .diags
                    .unsupported(range, "`foreach` in a constant function");
                Err(())
            }
            ast::StmtKind::Assertion(_)
            | ast::StmtKind::Immediate(_)
            | ast::StmtKind::Randcase(_)
            | ast::StmtKind::Randsequence(_)
            | ast::StmtKind::ClockingBlock(_) => fail(
                evaluator,
                range,
                "a verification statement in a constant function",
            ),
        }
    }

    /// Runs the body of a loop.
    fn body(&mut self, evaluator: &mut Evaluator<'_>, body: Option<ast::Stmt>) -> Ran {
        match body {
            Some(body) => self.execute(evaluator, &body),
            None => Ok(Flow::Next),
        }
    }

    fn for_loop(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::ForStmt,
        range: TextRange,
    ) -> Ran {
        let Some(spec) = statement.spec() else {
            return fail(evaluator, range, "`for` has no header");
        };
        let mut condition = None;
        let mut steps: Vec<SyntaxNode> = Vec::new();
        let mut in_steps = false;
        for child in spec.children() {
            if child.kind() == SyntaxKind::EXPR && !in_steps {
                condition = Some(child);
                in_steps = true;
            } else if in_steps {
                steps.push(child);
            } else {
                self.step_of(evaluator, &child)?;
            }
        }
        loop {
            if let Some(condition) = &condition {
                match self.truth_of(evaluator, condition)? {
                    Some(true) => {}
                    _ => break,
                }
            }
            self.step(evaluator, range)?;
            match self.body(evaluator, statement.body())? {
                Flow::Broken => break,
                Flow::Returned => return Ok(Flow::Returned),
                Flow::Next | Flow::Continued => {}
            }
            for step in &steps {
                self.step_of(evaluator, step)?;
            }
        }
        Ok(Flow::Next)
    }

    /// A clause of a `for` header: an assignment, a declaration or an
    /// increment.
    fn step_of(&mut self, evaluator: &mut Evaluator<'_>, clause: &SyntaxNode) -> Ran {
        match clause.kind() {
            SyntaxKind::BLOCKING_ASSIGN => {
                // A clause `i++` of a `for` header is read as an assignment
                // without a value and an increment as its operator.
                let assignment = ast::BlockingAssign::from_syntax(clause.clone());
                let increment = clause
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                    .find(|token| matches!(token.kind(), SyntaxKind::PLUS2 | SyntaxKind::DASH2));
                match (assignment.value().is_none(), increment, assignment.lvalue()) {
                    (true, Some(token), Some(lvalue)) => {
                        let kind = if token.kind() == SyntaxKind::PLUS2 {
                            SyntaxKind::PLUS
                        } else {
                            SyntaxKind::DASH
                        };
                        self.increment(evaluator, &lvalue, kind, clause.text_range())
                    }
                    _ => self.assign(evaluator, &assignment, clause.text_range()),
                }
            }
            SyntaxKind::VAR_DECL => self.declare(evaluator, clause),
            SyntaxKind::INC_DEC_STMT => {
                self.inc_dec(evaluator, &ast::IncDecStmt::from_syntax(clause.clone()))
            }
            _ => fail(
                evaluator,
                clause.text_range(),
                "a clause of a `for` header is an assignment, a declaration or an increment",
            ),
        }
    }

    fn case(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::CaseStmt,
        range: TextRange,
    ) -> Ran {
        let Some(selector) = statement.selector() else {
            return fail(evaluator, range, "the `case` has no selector");
        };
        let keyword = statement.keyword().unwrap_or_default();
        let (x_wildcard, z_wildcard) = match keyword {
            "casex" => (true, true),
            "casez" => (false, true),
            _ => (false, false),
        };
        let ty = self.read(evaluator, |inner| inner.type_of(&selector));
        let Some(mut width) = ty.bit_width() else {
            if ty == DataType::Error {
                return Err(());
            }
            return fail(
                evaluator,
                selector.text_range(),
                format!("the selector of a `case` shall be integral, and this is a {ty}"),
            );
        };
        let mut sign = ty.sign().unwrap_or_default();
        let mut default = None;
        let mut items = Vec::new();
        for arm in statement.arms() {
            if arm.kind() == SyntaxKind::CASE_DEFAULT {
                default = Some(arm);
            } else if let Some(item) = ast::CaseItem::cast(arm) {
                for pattern in item.patterns() {
                    let ty = self.read(evaluator, |inner| inner.type_of(&pattern));
                    let Some(bits) = ty.bit_width() else {
                        if ty == DataType::Error {
                            return Err(());
                        }
                        return fail(
                            evaluator,
                            pattern.text_range(),
                            "an arm of a `case` shall be integral",
                        );
                    };
                    width = width.max(bits);
                    sign = signs_together(sign, ty.sign().unwrap_or_default());
                }
                items.push(item);
            }
        }
        let at = Context {
            width: Some(width),
            sign: Some(sign),
            zero_replication: false,
        };
        let selector_range = selector.text_range();
        let selector = self
            .read(evaluator, |inner| inner.eval(&selector, at, true))
            .value
            .as_ref()
            .and_then(integral_bits);
        let Some(selector) = selector else {
            return fail(
                evaluator,
                selector_range,
                "the selector of a `case` is not a constant",
            );
        };
        let selector = selector.resized(width, sign);
        for item in items {
            for pattern in item.patterns() {
                let candidate = self
                    .read(evaluator, |inner| inner.eval(&pattern, at, true))
                    .value
                    .as_ref()
                    .and_then(integral_bits)
                    .ok_or(())?;
                if case_match(
                    &selector,
                    &candidate.resized(width, sign),
                    x_wildcard,
                    z_wildcard,
                ) {
                    return self.body(evaluator, item.statement());
                }
            }
        }
        match default
            .and_then(ast::CaseDefault::cast)
            .and_then(|default| default.statement())
        {
            Some(statement) => self.execute(evaluator, &statement),
            None => Ok(Flow::Next),
        }
    }

    /// The variable an assignment assigns, and the selects it names in it.
    fn target(
        &self,
        evaluator: &mut Evaluator<'_>,
        lvalue: &ast::Lvalue,
    ) -> Result<(String, Vec<SyntaxNode>), ()> {
        let Some(expression) = lvalue.expr() else {
            return report(
                evaluator,
                lvalue.syntax().text_range(),
                "the assignment has no left-hand side",
            );
        };
        let Some(path) = ast::PathExpr::cast(expression.clone()) else {
            evaluator.diags.unsupported(
                expression.text_range(),
                "an assignment to a concatenation in a constant function",
            );
            return Err(());
        };
        let segments: Vec<String> = path.segments().collect();
        let [name] = segments.as_slice() else {
            return report(
                evaluator,
                expression.text_range(),
                "a constant function shall not assign a hierarchical name",
            );
        };
        if !self.variables.contains_key(name) {
            return report(
                evaluator,
                expression.text_range(),
                format!(
                    "a constant function shall only assign its own variables, its arguments and its name, and `{name}` is none of them"
                ),
            );
        }
        Ok((name.clone(), path.selects().collect()))
    }

    fn assign(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        assignment: &ast::BlockingAssign,
        range: TextRange,
    ) -> Ran {
        let Some(lvalue) = assignment.lvalue() else {
            return fail(evaluator, range, "the assignment has no left-hand side");
        };
        let Some(value) = assignment.value() else {
            return fail(evaluator, range, "the assignment has no value");
        };
        if assignment.control().is_some() {
            return fail(
                evaluator,
                range,
                "a timing control on an assignment in a constant function",
            );
        }
        let (name, selects) = self.target(evaluator, &lvalue)?;
        let operator = assignment
            .syntax()
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .map(|token| token.kind())
            .find(|kind| is_compound_assignment(*kind));
        let ty = self
            .variables
            .get(&name)
            .and_then(|binding| binding.ty().cloned())
            .unwrap_or(DataType::Error);
        let current = self
            .variables
            .get(&name)
            .and_then(|binding| binding.value().cloned());
        let right = self.value_of(evaluator, &value, Some(&ty))?;
        let new = if let Some(operator) = operator {
            let Some(current) = current else {
                return fail(
                    evaluator,
                    range,
                    "the left-hand side of the assignment is not a value",
                );
            };
            let selected = self.selected(&current, &selects, &ty, evaluator)?;
            let (selected, selected_type) = selected;
            let applied = apply(
                operator,
                &selected,
                &right,
                &selected_type,
                evaluator,
                range,
            )?;
            self.with_selection(&current, &selects, &ty, &applied, evaluator)?
        } else {
            match current {
                Some(current) if !selects.is_empty() => {
                    self.with_selection(&current, &selects, &ty, &right, evaluator)?
                }
                _ => right,
            }
        };
        self.store(&name, &selects, new)
    }

    /// What the selects name in `value`: the selected bits, and their type.
    fn selected(
        &mut self,
        value: &Value,
        selects: &[SyntaxNode],
        ty: &DataType,
        evaluator: &mut Evaluator<'_>,
    ) -> Result<(Value, DataType), ()> {
        let mut selected = value.clone();
        let mut selected_type = ty.clone();
        for select in selects {
            let (selection, width) = self
                .read(evaluator, |inner| {
                    inner.selection(&selected_type, select, true)
                })
                .map_err(|_| ())?;
            let Value::Int(bits, _) = &selected else {
                return Err(());
            };
            selected = Value::Int(selection.of(bits), Sign::Unsigned);
            selected_type = Evaluator::selected_type(&selected_type, width);
        }
        Ok((selected, selected_type))
    }

    /// `value` with what the selects name replaced by `replacement`.
    fn with_selection(
        &mut self,
        value: &Value,
        selects: &[SyntaxNode],
        ty: &DataType,
        replacement: &Value,
        evaluator: &mut Evaluator<'_>,
    ) -> Result<Value, ()> {
        if selects.is_empty() {
            return Ok(replacement.clone());
        }
        let mut current = value.clone();
        let mut current_type = ty.clone();
        for select in selects {
            let (selection, _) = self
                .read(evaluator, |inner| {
                    inner.selection(&current_type, select, true)
                })
                .map_err(|_| ())?;
            let Value::Int(mut bits, sign) = current else {
                return Err(());
            };
            let Some(replacement_bits) = integral_bits(replacement) else {
                return Err(());
            };
            selection.store(&mut bits, &replacement_bits);
            current_type = DataType::vector(bits.width(), sign);
            current = Value::Int(bits, sign);
        }
        Ok(current)
    }

    /// `++` or `--` as a statement: the left-hand side takes its value plus
    /// or minus one.
    fn inc_dec(&mut self, evaluator: &mut Evaluator<'_>, statement: &ast::IncDecStmt) -> Ran {
        let range = statement.syntax().text_range();
        let Some(lvalue) = statement.lvalue() else {
            return fail(evaluator, range, "the increment has no left-hand side");
        };
        let kind = if statement.operator() == Some("++") {
            SyntaxKind::PLUS
        } else {
            SyntaxKind::DASH
        };
        self.increment(evaluator, &lvalue, kind, range)
    }

    /// `lvalue++` or `lvalue--`: the variable takes its value plus or minus
    /// one, in what the selects name.
    fn increment(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        lvalue: &ast::Lvalue,
        kind: SyntaxKind,
        range: TextRange,
    ) -> Ran {
        let (name, selects) = self.target(evaluator, lvalue)?;
        let ty = self
            .variables
            .get(&name)
            .and_then(|binding| binding.ty().cloned())
            .unwrap_or(DataType::Error);
        let Some(current) = self
            .variables
            .get(&name)
            .and_then(|binding| binding.value().cloned())
        else {
            return fail(
                evaluator,
                range,
                "the left-hand side of the increment is not a value",
            );
        };
        let (selected, selected_type) = self.selected(&current, &selects, &ty, evaluator)?;
        let one = Value::int(1, selected_type.bit_width().unwrap_or(32), Sign::Unsigned);
        let applied = apply(kind, &selected, &one, &selected_type, evaluator, range)?;
        let new = self.with_selection(&current, &selects, &ty, &applied, evaluator)?;
        self.store(&name, &[], new)
    }

    /// Stores a new value in a variable of the frame.
    fn store(&mut self, name: &str, _selects: &[SyntaxNode], value: Value) -> Ran {
        match self.variables.get_mut(name) {
            Some(Binding::Value { ty, value: slot }) => {
                *slot = Some(value.convert_to(ty));
                Ok(Flow::Next)
            }
            _ => Err(()),
        }
    }
}

/// Reports and fails.
fn report<T>(
    evaluator: &mut Evaluator<'_>,
    range: TextRange,
    message: impl Into<String>,
) -> Result<T, ()> {
    evaluator.diags.error(range, message);
    Err(())
}

/// Whether a token is a compound assignment operator.
fn is_compound_assignment(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::PLUS_EQ
            | SyntaxKind::DASH_EQ
            | SyntaxKind::STAR_EQ
            | SyntaxKind::SLASH_EQ
            | SyntaxKind::PERCENT_EQ
            | SyntaxKind::AMP_EQ
            | SyntaxKind::PIPE_EQ
            | SyntaxKind::CARET_EQ
            | SyntaxKind::SHL_EQ
            | SyntaxKind::SHR_EQ
            | SyntaxKind::ASHL_EQ
            | SyntaxKind::ASHR_EQ
    )
}

/// A binary operator applied to two values at the width of their type.
fn apply(
    operator: SyntaxKind,
    left: &Value,
    right: &Value,
    ty: &DataType,
    evaluator: &mut Evaluator<'_>,
    range: TextRange,
) -> Result<Value, ()> {
    if ty.is_real() {
        let (Some(left), Some(right)) = (left.as_real(), right.as_real()) else {
            return Ok(Value::Real(f64::NAN));
        };
        return Ok(Value::Real(match operator {
            SyntaxKind::PLUS | SyntaxKind::PLUS_EQ => left + right,
            SyntaxKind::DASH | SyntaxKind::DASH_EQ => left - right,
            SyntaxKind::STAR | SyntaxKind::STAR_EQ => left * right,
            SyntaxKind::SLASH | SyntaxKind::SLASH_EQ => left / right,
            SyntaxKind::PERCENT | SyntaxKind::PERCENT_EQ => left % right,
            _ => return report(evaluator, range, "this operator needs integral operands"),
        }));
    }
    let Some(width) = ty.bit_width() else {
        return report(
            evaluator,
            range,
            "this operator needs integral or real operands",
        );
    };
    let sign = ty.sign().unwrap_or_default();
    let (Some(left), Some(right)) = (integral_bits(left), integral_bits(right)) else {
        return Err(());
    };
    let left = left.resized(width, sign);
    let right = right.resized(width, sign);
    Ok(Value::Int(
        match operator {
            SyntaxKind::PLUS | SyntaxKind::PLUS_EQ => left.add(&right, width, sign),
            SyntaxKind::DASH | SyntaxKind::DASH_EQ => left.sub(&right, width, sign),
            SyntaxKind::STAR | SyntaxKind::STAR_EQ => left.mul(&right, width, sign),
            SyntaxKind::SLASH | SyntaxKind::SLASH_EQ => left.div(&right, width, sign),
            SyntaxKind::PERCENT | SyntaxKind::PERCENT_EQ => left.rem(&right, width, sign),
            SyntaxKind::AMP | SyntaxKind::AMP_EQ => left.and(&right, width, sign),
            SyntaxKind::PIPE | SyntaxKind::PIPE_EQ => left.or(&right, width, sign),
            SyntaxKind::CARET | SyntaxKind::CARET_EQ => left.xor(&right, width, sign),
            SyntaxKind::SHL | SyntaxKind::SHL_EQ => left.shl(&right, width, sign),
            SyntaxKind::SHR | SyntaxKind::SHR_EQ => left.shr(&right, width, sign),
            SyntaxKind::ASHL | SyntaxKind::ASHL_EQ => left.shl(&right, width, sign),
            _ => left.shr_arithmetic(&right, width, sign),
        },
        sign,
    ))
}
