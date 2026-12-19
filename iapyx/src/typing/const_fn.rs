//! Constant functions: a function called where a constant is needed, run on
//! constant arguments while the design is elaborated (IEEE 1364-2005
//! §10.3.5; IEEE 1800-2017 §13.4).
//!
//! The body runs as a small straight-line program. Its variables are the
//! arguments, what the body declares and the function's own name, which
//! holds the result; nothing outside them is assigned, and a hierarchical
//! name is not read. Every statement and every pass of a loop costs a step
//! of a budget, so a loop that never ends is reported, not waited for.

mod validate;

use std::collections::BTreeMap;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{ArrayDimension, DataType, ElementType, Range, VectorType};
use crate::typing::declaration::bind_typedef;
use crate::typing::evaluator::{checked_total, Context, Evaluated, Evaluator, Unwrapped, SELF};
use crate::typing::expr::{integral_bits, signs_together, value_selections, Selected, Selection};
use crate::typing::literal::MAX_WIDTH;
use crate::typing::methods::{
    deferred_array_method, dotted_method_name, method_of, putc, string_byte, string_written,
    writing_method, Method,
};
use crate::typing::operators::{strings_equal, Operand};
use crate::typing::scope::{identifier_key, Binding, Resolver};
use crate::typing::time::TimeScale;
use crate::typing::value::Value;

/// What a statement leaves the function in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Next,
    Returned,
    Broken,
    Continued,
    Disabled(TextRange),
}

/// The bindings of one call of a constant function.
struct Frame {
    /// The function's name, which holds its result.
    name: String,
    bindings: BTreeMap<String, Local>,
    shadowed: Vec<Vec<(String, Option<Local>)>>,
    disable_targets: validate::DisableTargets,
}

enum Local {
    FunctionResult(Binding, Option<AggregateSize>),
    Variable(Binding, Option<AggregateSize>),
    /// A parameter, typedef or enum literal, available in later declarations.
    ConstantOrType(Binding),
}

impl Local {
    fn binding(&self) -> &Binding {
        match self {
            Self::FunctionResult(binding, _)
            | Self::Variable(binding, _)
            | Self::ConstantOrType(binding) => binding,
        }
    }
}

/// The scope of a call: the frame's bindings, above the scope where the
/// function was declared. One name is read in the frame; a path of several names is
/// not read at all (§10.3.5: no hierarchical reference).
struct Locals<'a> {
    parent: &'a dyn Resolver,
    bindings: &'a BTreeMap<String, Local>,
    read_values: bool,
}

impl Resolver for Locals<'_> {
    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        if self.bindings.contains_key(identifier_key(name)) {
            None
        } else {
            self.parent.reference_error(name, at)
        }
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let [name] = path else {
            return None;
        };
        match self.bindings.get(identifier_key(name)) {
            Some(Local::Variable(binding, _) | Local::FunctionResult(binding, _))
                if !self.read_values =>
            {
                binding.ty().cloned().map(Binding::variable)
            }
            Some(local) => Some(local.binding().clone()),
            None => self.parent.lookup(path),
        }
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
        let [name] = path else {
            return None;
        };
        match self.bindings.get(identifier_key(name)) {
            None | Some(Local::FunctionResult(..)) => self.parent.function(path),
            Some(_) => None,
        }
    }

    fn enter_constant_function(&self, function: &ast::FunctionDecl) -> Result<(), &'static str> {
        self.parent.enter_constant_function(function)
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
    /// Check an untaken constant call's arguments and referenced bodies, then
    /// determine its return type without executing it.
    pub(crate) fn constant_call_type(
        &mut self,
        call: &ast::Call,
        function: &ast::FunctionDecl,
    ) -> Evaluated {
        match validate::call_tree(call, self.scope) {
            Ok(functions) => {
                for function in &functions {
                    if !self.check_body_types(function) {
                        return Self::poison();
                    }
                }
            }
            Err(error) => return self.invalid_function_body(error),
        }
        self.call_function(call, function, false)
    }

    /// Type the expressions of a referenced body without running it, so an
    /// error in a branch a call does not take is still reported (IEEE 1800
    /// §13.4.3). The ports and the declarations of the body are only typed.
    /// An expression naming a variable declared in a nested scope is left
    /// to the call that runs it. Returns whether the body is well typed.
    fn check_body_types(&mut self, function: &ast::FunctionDecl) -> bool {
        let Some(name) = function.name() else {
            return true;
        };
        let errors = self.diags.error_count();
        let declaring_scope = self.scope.declaring_scope().unwrap_or(self.scope);
        let ports: Vec<ast::TfPort> = function.ports().collect();
        let Some(port_types) = self.port_types(function, &ports) else {
            return self.diags.error_count() == errors;
        };
        let variables = ports
            .iter()
            .zip(port_types)
            .filter_map(|(port, ty)| {
                Some((
                    identifier_key(port.name()?).to_owned(),
                    Binding::Value {
                        ty: ty?,
                        value: None,
                    },
                ))
            })
            .collect();
        let return_type = self
            .in_scope(declaring_scope)
            .function_return_type(function);
        if return_type == DataType::Error {
            return self.diags.error_count() == errors;
        }
        let Some(frame) = self.frame(
            function,
            name,
            variables,
            &return_type,
            validate::DisableTargets::new(),
            true,
        ) else {
            return self.diags.error_count() == errors;
        };
        let nested = validate::nested_names(function);
        for root in validate::body_expressions(function, &nested) {
            frame.read_declarations(self, |inner| inner.type_of(&root));
        }
        self.diags.error_count() == errors
    }

    fn invalid_function_body(&mut self, error: validate::BodyError) -> Evaluated {
        match error {
            validate::BodyError::Invalid(range, message) => self.error(range, message),
            validate::BodyError::VariableRead(range, message) => {
                self.diags.runtime_value_error(range, message);
                Self::poison()
            }
        }
    }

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
        let Some(name) = function.name() else {
            return self.error(node.text_range(), "the function has no name");
        };
        let args = Self::arguments(call);
        let Some(variables) = self.bind_arguments(function, name, &args, node.text_range(), want)
        else {
            return Self::poison();
        };
        if !want {
            return Evaluated::new(return_type, None);
        }
        if self.spendings.calls.get() >= self.options.max_call_depth {
            self.diags.evaluation_limited = true;
            return self.error(
                node.text_range(),
                format!(
                    "constant functions call one another deeper than {} levels",
                    self.options.max_call_depth
                ),
            );
        }
        if let Err(message) = self.scope.enter_constant_function(function) {
            return self.error(node.text_range(), message);
        }
        if let Err(error) = validate::ports(function) {
            return self.invalid_function_body(error);
        }
        let disable_targets = match validate::body(function, declaring_scope) {
            Ok(targets) => targets,
            Err(error) => return self.invalid_function_body(error),
        };
        // A declaration's initializer can call another constant function too.
        self.spendings.calls.set(self.spendings.calls.get() + 1);
        let result = self
            .frame(
                function,
                name,
                variables,
                &return_type,
                disable_targets,
                false,
            )
            .and_then(|mut frame| frame.run(self, function));
        self.spendings.calls.set(self.spendings.calls.get() - 1);
        Evaluated::new(return_type, result)
    }

    /// Match positional and named actuals to their ports before reading any
    /// values. Omitted arguments use their declaration-scope defaults (§13.5).
    fn bind_arguments(
        &mut self,
        function: &ast::FunctionDecl,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Option<BTreeMap<String, Binding>> {
        let ports: Vec<ast::TfPort> = function.ports().collect();
        let actuals = validate::match_arguments(name, &ports, args, range)
            .map_err(|(range, message)| self.diags.error(range, message))
            .ok()?;
        let declaring_scope = self.scope.declaring_scope().unwrap_or(self.scope);
        let port_types = self.port_types(function, &ports)?;
        let mut variables = BTreeMap::new();
        for ((port, supplied), port_type) in ports.iter().zip(actuals).zip(port_types) {
            let (Some(port_name), Some(port_type)) = (port.name(), port_type) else {
                continue;
            };
            let key = identifier_key(port_name);
            let ctx = Context::of_target(&port_type);
            let supplied_range = supplied.map_or(range, |argument| argument.syntax().text_range());
            let evaluated = if let Some(argument) = supplied {
                self.argument(argument, ctx, want)
            } else {
                let probing_constant = self.probing_constant;
                let mut default = self.in_scope(declaring_scope);
                default.probing_constant = probing_constant;
                default.value_of_node(&port.default_value()?, ctx, want)
            };
            if evaluated.ty == DataType::Error {
                return None;
            }
            if want && evaluated.value.is_none() {
                self.diags.error(
                    range,
                    format!("the argument `{port_name}` of `{name}` is not a constant"),
                );
                return None;
            }
            if evaluated.incompatible_assignment(&port_type, want) {
                self.diags.error(
                    supplied_range,
                    format!(
                        "the argument `{port_name}` of `{name}` is a value of type `{}`, and the port has type `{port_type}`",
                        evaluated.ty
                    ),
                );
                return None;
            }
            let value = evaluated.value.map(|v| v.convert_to(&port_type));
            variables.insert(
                key.to_owned(),
                Binding::Value {
                    ty: port_type,
                    value,
                },
            );
        }
        Some(variables)
    }

    /// The type of each port, by position: `None` for a port with no name.
    fn port_types(
        &mut self,
        function: &ast::FunctionDecl,
        ports: &[ast::TfPort],
    ) -> Option<Vec<Option<DataType>>> {
        let declaring_scope = self.scope.declaring_scope().unwrap_or(self.scope);
        // What the body declares, by name: a port with no type of its own
        // has the type of its declaration in the body, as `input n;
        // integer n;` makes `n` an integer (IEEE 1364-2005 §10.2.1).
        let mut declared: BTreeMap<String, DataType> = BTreeMap::new();
        for item in function.items() {
            if let ast::Item::Var(decl) = ast::Item::from_node(item) {
                for item in decl.names() {
                    let Some(name) = item.name() else { continue };
                    let key = identifier_key(name);
                    if ports
                        .iter()
                        .any(|port| port.name().map(identifier_key) == Some(key))
                    {
                        let mut signature = self.in_scope(declaring_scope);
                        let ty = signature
                            .type_in(decl.syntax())
                            .unwrap_or_else(DataType::logic);
                        declared.insert(key.to_owned(), signature.with_dimensions(&ty, &item));
                    }
                }
            }
        }
        // A port with no type of its own has the type of the port before it,
        // as `input int a, b` makes `b` an `int` too (IEEE 1800-2017 §13.3).
        let mut previous = DataType::logic();
        let mut types = Vec::with_capacity(ports.len());
        for port in ports {
            let Some(port_name) = port.name() else {
                types.push(None);
                continue;
            };
            let mut signature = self.in_scope(declaring_scope);
            let explicit = signature.type_in(port.syntax());
            // Inherit the base type only. Each ANSI declarator supplies its
            // own unpacked dimensions. A separate body declaration already
            // includes the dimensions of its declarator.
            let key = identifier_key(port_name);
            let body_type = declared.get(key).filter(|_| explicit.is_none());
            if let Some(base) = explicit {
                previous = base;
            } else if port.direction().is_some() {
                previous = DataType::logic();
            }
            let port_type = if let Some(ty) = body_type {
                ty.clone()
            } else {
                match port
                    .syntax()
                    .child_node(SyntaxKind::DECL_ITEM)
                    .and_then(ast::DeclItem::cast)
                {
                    Some(item) => signature.with_dimensions(&previous, &item),
                    None => previous.clone(),
                }
            };
            if port_type == DataType::Error {
                return None;
            }
            types.push(Some(port_type));
        }
        Some(types)
    }

    /// Initialize the locals and the implicit result after the arguments bind.
    fn frame(
        &mut self,
        function: &ast::FunctionDecl,
        name: &str,
        variables: BTreeMap<String, Binding>,
        return_type: &DataType,
        disable_targets: validate::DisableTargets,
        type_only: bool,
    ) -> Option<Frame> {
        let mut frame = Frame {
            name: name.to_owned(),
            bindings: variables
                .into_iter()
                .map(|(name, binding)| (name, Local::Variable(binding, None)))
                .collect(),
            shadowed: Vec::new(),
            disable_targets,
        };
        frame.bind(
            name,
            Local::FunctionResult(
                Binding::Value {
                    ty: return_type.clone(),
                    value: Value::initial(return_type),
                },
                None,
            ),
        );
        for item in function.items() {
            let decl = match ast::Item::from_node(item) {
                ast::Item::Var(decl) => decl,
                ast::Item::Param(decl) => {
                    frame.declare_parameters(self, &decl).ok()?;
                    continue;
                }
                ast::Item::Typedef(decl) => {
                    frame.declare_typedef(self, &decl).ok()?;
                    continue;
                }
                _ => continue,
            };
            let ty = frame
                .read_declarations(self, |inner| inner.type_in(decl.syntax()))
                .unwrap_or_else(DataType::logic);
            if ty == DataType::Error {
                return None;
            }
            for declared in decl.names() {
                let Some(declared_name) = declared.name() else {
                    continue;
                };
                let item_type =
                    frame.read_declarations(self, |inner| inner.with_dimensions(&ty, &declared));
                // A port declared again in the body, as `input n;
                // integer n;`, keeps the value of its argument.
                let start = match frame.binding(declared_name).and_then(Binding::value) {
                    Some(value) => Some(value.convert_to(&item_type)),
                    None => Value::initial(&item_type),
                };
                frame.bind(
                    declared_name,
                    Local::Variable(
                        Binding::Value {
                            ty: item_type.clone(),
                            value: start,
                        },
                        None,
                    ),
                );
                if let Some(init) = declared.value() {
                    if type_only {
                        frame.read_declarations(self, |inner| {
                            inner.check_assignment(&init, &item_type);
                        });
                        continue;
                    }
                    // A later declaration can shadow a name used in this initializer.
                    let value = frame.value_of(self, &init, Some(&item_type)).ok()?;
                    frame
                        .store(
                            self,
                            declared_name,
                            &Target::default(),
                            value,
                            declared.syntax().text_range(),
                        )
                        .ok()?;
                }
            }
        }
        Some(frame)
    }
}

impl Frame {
    fn binding(&self, name: &str) -> Option<&Binding> {
        self.bindings.get(identifier_key(name)).map(Local::binding)
    }

    fn bind(&mut self, name: &str, local: Local) {
        let name = identifier_key(name).to_owned();
        let previous = self.bindings.insert(name.clone(), local);
        if let Some(block) = self.shadowed.last_mut() {
            block.push((name, previous));
        }
    }

    /// Parameters are constants in both views of the frame. Read their
    /// declarations in order, with the arguments and variables only typed.
    fn declare_parameters(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        decl: &ast::ParamDecl,
    ) -> Result<(), ()> {
        let (signing, written) = self.read_declarations(evaluator, |inner| {
            let signing = inner.signing_only(decl.syntax());
            let written = if signing.is_none() {
                inner.type_in(decl.syntax())
            } else {
                None
            };
            (signing, written)
        });
        for assign in decl.assignments() {
            let (name, binding) = self
                .read_declarations(evaluator, |inner| {
                    inner.parameter(&assign, written.as_ref(), signing)
                })
                .ok_or(())?;
            self.bind(&name, Local::ConstantOrType(binding));
        }
        Ok(())
    }

    fn declare_typedef(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        decl: &ast::TypedefDecl,
    ) -> Result<(), ()> {
        if decl.is_forward() {
            evaluator.diags.unsupported(
                decl.syntax().text_range(),
                "a forward typedef in a constant function",
            );
            return Err(());
        }
        let (name, ty) = self
            .read_declarations(evaluator, |inner| inner.typedef(decl))
            .ok_or(())?;
        if ty == DataType::Error {
            return Err(());
        }
        bind_typedef(decl, &name, ty, |name, binding| {
            self.bind(name, Local::ConstantOrType(binding));
        });
        Ok(())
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
            bindings: &self.bindings,
            read_values: true,
        };
        // A pattern key may use a local's type, but its current value is
        // available only to expressions executed by this call (§10.9.1).
        let declarations = Locals {
            read_values: false,
            ..locals
        };
        let probing_constant = evaluator.probing_constant;
        let mut inner = evaluator.in_scope(&locals);
        inner.constant_scope = &declarations;
        inner.probing_constant = probing_constant;
        body(&mut inner)
    }

    fn read_declarations<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        self.read(evaluator, |inner| {
            body(&mut inner.in_scope(inner.constant_scope))
        })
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
        self.binding(&self.name).and_then(Binding::value).cloned()
    }

    /// Spends one step of the budget of the call.
    fn step(&self, evaluator: &mut Evaluator<'_>, range: TextRange) -> Ran {
        let steps = evaluator.spendings.steps.get() + 1;
        evaluator.spendings.steps.set(steps);
        if steps > evaluator.options.max_steps {
            evaluator.diags.evaluation_limited = true;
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
                    self.bindings.insert(name, binding);
                }
                None => {
                    self.bindings.remove(&name);
                }
            }
        }
        result
    }

    /// Declares what a block item of the body declares, and reads its
    /// initial value.
    fn declare(&mut self, evaluator: &mut Evaluator<'_>, item: &SyntaxNode) -> Ran {
        let declaration = match ast::Item::from_node(item.clone()) {
            ast::Item::Var(decl) => Some(decl),
            ast::Item::Param(decl) => {
                self.declare_parameters(evaluator, &decl)?;
                return Ok(Flow::Next);
            }
            ast::Item::Typedef(decl) => {
                self.declare_typedef(evaluator, &decl)?;
                return Ok(Flow::Next);
            }
            _ => ast::VarDecl::cast(item.clone()),
        };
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
            let Some(name) = declared.name() else {
                continue;
            };
            let item_type = self.read(evaluator, |inner| inner.with_dimensions(&ty, &declared));
            let value = match declared.value() {
                Some(init) => Some(self.value_of(evaluator, &init, Some(&item_type))?),
                None => Value::initial(&item_type),
            };
            self.bind(
                name,
                Local::Variable(
                    Binding::Value {
                        ty: item_type,
                        value,
                    },
                    None,
                ),
            );
        }
        Ok(Flow::Next)
    }

    fn execute(&mut self, evaluator: &mut Evaluator<'_>, statement: &ast::Stmt) -> Ran {
        let range = statement.syntax().text_range();
        self.step(evaluator, range)?;
        match statement.kind() {
            ast::StmtKind::Null => Ok(Flow::Next),
            ast::StmtKind::Unclassified => {
                evaluator
                    .diags
                    .unsupported(range, "an unrecognized statement in a constant function");
                Err(())
            }
            ast::StmtKind::Seq(block) => self.scoped(|frame| {
                for item in block.items() {
                    frame.declare(evaluator, &item)?;
                }
                for inner in block.statements() {
                    match frame.execute(evaluator, &inner)? {
                        Flow::Next => {}
                        Flow::Disabled(target) if block.syntax().text_range() == target => break,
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
                        exit @ (Flow::Returned | Flow::Disabled(_)) => break Ok(exit),
                        Flow::Next | Flow::Continued => {}
                    }
                }
            }
            ast::StmtKind::DoWhile(statement) => loop {
                self.step(evaluator, range)?;
                match self.body(evaluator, statement.body())? {
                    Flow::Broken => break Ok(Flow::Next),
                    exit @ (Flow::Returned | Flow::Disabled(_)) => break Ok(exit),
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
                        exit @ (Flow::Returned | Flow::Disabled(_)) => return Ok(exit),
                        Flow::Next | Flow::Continued => {}
                    }
                }
                Ok(Flow::Next)
            }
            ast::StmtKind::Forever(statement) => loop {
                self.step(evaluator, range)?;
                match self.body(evaluator, statement.body())? {
                    Flow::Broken => break Ok(Flow::Next),
                    exit @ (Flow::Returned | Flow::Disabled(_)) => return Ok(exit),
                    Flow::Next | Flow::Continued => {}
                }
            },
            ast::StmtKind::Blocking(assignment) => self.assign(evaluator, assignment, range),
            ast::StmtKind::IncDec(statement) => self.inc_dec(evaluator, statement),
            ast::StmtKind::Return(statement) => {
                if let Some(value) = statement.value() {
                    let ty = self
                        .binding(&self.name)
                        .and_then(|binding| binding.ty().cloned())
                        .unwrap_or(DataType::Error);
                    let value = self.value_of(evaluator, &value, Some(&ty))?;
                    let name = self.name.clone();
                    self.store(evaluator, &name, &Target::default(), value, range)?;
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
            ast::StmtKind::Disable(statement) => {
                let target = self.disable_targets[&statement.syntax().text_range()];
                Ok(Flow::Disabled(target))
            }
            ast::StmtKind::Trigger(_) => {
                fail(evaluator, range, "an event trigger in a constant function")
            }
            ast::StmtKind::ProcdAssign(_) => fail(
                evaluator,
                range,
                "a procedural continuous assignment in a constant function",
            ),
            ast::StmtKind::Task(task) => {
                // A method of a string that writes it is called as a
                // statement (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15).
                if let Some(call) = task.call() {
                    if let Some(flow) = self.string_method(evaluator, &call)? {
                        return Ok(flow);
                    }
                    if let Some(callee) = call.callee() {
                        if self.array_method(evaluator, &callee)? {
                            return Err(());
                        }
                    }
                } else if let Some(callee) = task
                    .syntax()
                    .child_node(SyntaxKind::PATH_EXPR)
                    .and_then(ast::PathExpr::cast)
                {
                    if self.array_method(evaluator, &callee)? {
                        return Err(());
                    }
                }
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
            ast::StmtKind::Expr(statement) => {
                // `void'(s.itoa(5));` calls the method as a statement does
                // (IEEE 1800-2017 §6.24, §13.4).
                if let Some(call) = void_call(statement) {
                    if let Some(flow) = self.string_method(evaluator, &call)? {
                        return Ok(flow);
                    }
                    if let Some(callee) = call.callee() {
                        if self.array_method(evaluator, &callee)? {
                            return Err(());
                        }
                    }
                }
                evaluator
                    .diags
                    .unsupported(range, "an expression as a statement of a constant function");
                Err(())
            }
            ast::StmtKind::Foreach(statement) => {
                self.scoped(|frame| frame.foreach_loop(evaluator, statement, range))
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
                exit @ (Flow::Returned | Flow::Disabled(_)) => return Ok(exit),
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

    /// `foreach ( a [ i, j ] ) body`: each loop variable takes, in nested
    /// loops, the indices of one dimension of `a`, from the left bound of
    /// its range to its right bound, and the body runs once for each
    /// (IEEE 1800-2017 §12.7.5). A loop variable is an `int` of the loop
    /// alone. An empty slot skips its dimension, and a header that names
    /// no loop variable runs the body not at all.
    fn foreach_loop(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::ForeachStmt,
        range: TextRange,
    ) -> Ran {
        let Some(path) = statement.array() else {
            return fail(evaluator, range, "`foreach` names no array");
        };
        let ty = self.read(evaluator, |inner| inner.type_of(path.syntax()));
        if ty == DataType::Error {
            return Err(());
        }
        let iterated = path.syntax().text().to_owned();
        let dimensions = foreach_dimensions(&ty);
        let names = loop_variable_slots(statement.syntax());
        let named = names.iter().filter(|name| name.is_some()).count();
        let mut slots = Vec::new();
        let mut holds_none = false;
        for (index, name) in names.into_iter().enumerate() {
            // An empty slot iterates nothing, so it reads no value either.
            let Some(variable) = name else {
                slots.push(Slot::Skipped);
                continue;
            };
            match dimensions.get(index) {
                Some(Iterated::Fixed(bound)) => slots.push(Slot::Variable(variable, *bound)),
                // The elements a dynamic array or a queue holds are read
                // from its value when the loop starts (IEEE 1800-2017
                // §12.7.5, §7.5.1, §7.10.1); none have been indexed by a
                // loop variable of their own only when the dimension is the
                // first the loop variables name.
                Some(Iterated::Values(Values::Associative)) => {
                    evaluator.diags.unsupported(
                        variable.text_range(),
                        "`foreach` over an associative array in a constant function",
                    );
                    return Err(());
                }
                Some(Iterated::Values(kind)) => {
                    let value = if index == 0 {
                        self.value_of(evaluator, path.syntax(), None).ok()
                    } else {
                        None
                    };
                    let Some(Value::Array(elements)) = value else {
                        evaluator.diags.unsupported(
                            variable.text_range(),
                            format!(
                                "`foreach` over a {kind}, nested in another dimension of its array, \
                                 in a constant function"
                            ),
                        );
                        return Err(());
                    };
                    // An empty one runs no pass, but its header is still
                    // checked whole.
                    if elements.is_empty() {
                        holds_none = true;
                        slots.push(Slot::Skipped);
                        continue;
                    }
                    slots.push(Slot::Variable(
                        variable,
                        Range::new(0, elements.len() as i128 - 1),
                    ));
                }
                None => {
                    // What has no dimension for its loop variable: the array
                    // itself when it has none, else the first extra one.
                    let at = if index == 0 {
                        path.syntax().text_range()
                    } else {
                        variable.text_range()
                    };
                    return fail(
                        evaluator,
                        at,
                        format!(
                            "a `foreach` names no more loop variables than its array has dimensions: \
                             `{iterated}` has {}, and this one names {named} loop variables",
                            dimensions.len()
                        ),
                    );
                }
            }
        }
        if holds_none || !slots.iter().any(|slot| matches!(slot, Slot::Variable(..))) {
            return Ok(Flow::Next);
        }
        let loops = Loops {
            statement,
            slots,
            range,
        };
        match self.foreach_level(evaluator, &loops, 0)? {
            Flow::Broken => Ok(Flow::Next),
            other => Ok(other),
        }
    }

    /// One slot of a `foreach`: the body once every loop variable is bound,
    /// else a pass over the dimension of this slot for each value of the
    /// variables in the slots after it.
    fn foreach_level(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        loops: &Loops<'_>,
        level: usize,
    ) -> Ran {
        let (variable, bound) = match loops.slots.get(level) {
            None => {
                self.step(evaluator, loops.range)?;
                return self.body(evaluator, loops.statement.body());
            }
            Some(Slot::Skipped) => return self.foreach_level(evaluator, loops, level + 1),
            Some(Slot::Variable(variable, bound)) => (variable, *bound),
        };
        let name = variable.text();
        let step = if bound.is_ascending() { 1 } else { -1 };
        let mut index = bound.left;
        loop {
            self.bind(name, loop_variable(index));
            match self.foreach_level(evaluator, loops, level + 1)? {
                Flow::Next | Flow::Continued => {}
                exit => break Ok(exit),
            }
            // The next index follows the value the loop variable has at the
            // end of the pass, which the body may have assigned.
            let Some(next) = self
                .binding(name)
                .and_then(Binding::value)
                .and_then(Value::to_i128)
                .and_then(|current| current.checked_add(step))
            else {
                return Err(());
            };
            if bound.position(next).is_none() {
                break Ok(Flow::Next);
            }
            index = next;
        }
    }

    /// A `case ... inside` (IEEE 1800-2017 §12.5.2, §11.4.13): each value of
    /// an arm and each range `[low:high]` of one is a member of a set the
    /// selector is compared with as `inside` compares it, by the wildcard
    /// equality or by its two bounds, and the first arm it is inside runs;
    /// an arm whose comparison is unknown is not one it is inside. The arms
    /// are typed before the selector is read, and those after the arm that
    /// runs are not read. With no arm that matches, the `default` runs, else
    /// the statement after the `case`.
    fn case_inside(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::CaseStmt,
        selector: &SyntaxNode,
        selector_type: &DataType,
        range: TextRange,
    ) -> Ran {
        if !selector_type.is_integral() && *selector_type != DataType::String {
            return fail(
                evaluator,
                selector.text_range(),
                format!(
                    "the selector of `case ... inside` shall be integral or a string, and this is a {selector_type}"
                ),
            );
        }
        let mut members: Vec<SyntaxElement> = Vec::new();
        let mut arms: Vec<ast::CaseItem> = Vec::new();
        let mut default = None;
        for arm in statement.arms() {
            if arm.kind() == SyntaxKind::CASE_DEFAULT {
                default = Some(arm);
            } else if let Some(item) = ast::CaseItem::cast(arm) {
                for member in item
                    .syntax()
                    .children()
                    .filter(|child| child.kind() == SyntaxKind::VALUE_RANGE || ast::is_expr(child))
                {
                    members.push(SyntaxElement::Node(member));
                    arms.push(item.clone());
                }
            }
        }
        let results = self.read(evaluator, |inner| {
            inner
                .inside_members(
                    &SyntaxElement::Node(selector.clone()),
                    &members,
                    range,
                    true,
                    true,
                )
                .ok()
        });
        let Some(results) = results else {
            return Err(());
        };
        for (result, item) in results.into_iter().zip(arms) {
            if result == Bit::One {
                return self.body(evaluator, item.statement());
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

    fn case(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::CaseStmt,
        range: TextRange,
    ) -> Ran {
        if let Some(keyword) = statement
            .syntax()
            .children_with_tokens()
            .find(|element| element.kind() == SyntaxKind::KW_matches)
        {
            evaluator.diags.unsupported(
                keyword.text_range(),
                "`case ... matches` in a constant function",
            );
            return Err(());
        }
        let Some(selector) = statement.selector() else {
            return fail(evaluator, range, "the `case` has no selector");
        };
        let keyword = statement.keyword().unwrap_or_default();
        let (x_wildcard, z_wildcard) = match keyword {
            "casex" => (true, true),
            "casez" => (false, true),
            _ => (false, false),
        };
        let selector_type = self.read(evaluator, |inner| {
            inner.value_of_node(&selector, SELF, false).ty
        });
        if selector_type == DataType::Error {
            return Err(());
        }
        if statement.is_inside() {
            return self.case_inside(evaluator, statement, &selector, &selector_type, range);
        }
        let Some(mut width) = selector_type.bit_width() else {
            if selector_type == DataType::String {
                return self.string_case(evaluator, &selector, &selector_type, statement);
            }
            return fail(
                evaluator,
                selector.text_range(),
                format!(
                    "the selector of a `case` shall be integral, and this is a {selector_type}"
                ),
            );
        };
        let mut sign = selector_type.sign().unwrap_or_default();
        let mut default = None;
        let mut items = Vec::new();
        for arm in statement.arms() {
            if arm.kind() == SyntaxKind::CASE_DEFAULT {
                default = Some(arm);
            } else if let Some(item) = ast::CaseItem::cast(arm) {
                for pattern in item.patterns() {
                    let ty = self.read(evaluator, |inner| {
                        inner.value_of_node(&pattern, SELF, false).ty
                    });
                    let Some(bits) = ty.bit_width() else {
                        if ty == DataType::Error {
                            return Err(());
                        }
                        if ty == DataType::String {
                            return self.string_case(
                                evaluator,
                                &selector,
                                &selector_type,
                                statement,
                            );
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

    /// A `case` beside a string (IEEE 1800-2017 §12.5, §13.4, §6.16): the
    /// selector and the expression of each arm are compared in order, by
    /// their characters as `==` compares them, and the first arm that
    /// matches runs. Each shall be a string or an integral value, and every
    /// arm is typed before the selector is read. A string has no bit to
    /// treat as a don't-care, so `casez` and `casex` read as `case`.
    fn string_case(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        selector: &SyntaxNode,
        selector_type: &DataType,
        statement: &ast::CaseStmt,
    ) -> Ran {
        let beside = "shall be a string or an integral value";
        if *selector_type != DataType::String && !selector_type.is_integral() {
            return fail(
                evaluator,
                selector.text_range(),
                format!(
                    "the selector of a `case` beside a string {beside}, and this is a {selector_type}"
                ),
            );
        }
        let mut default = None;
        let mut items = Vec::new();
        for arm in statement.arms() {
            if arm.kind() == SyntaxKind::CASE_DEFAULT {
                default = Some(arm);
            } else if let Some(item) = ast::CaseItem::cast(arm) {
                for pattern in item.patterns() {
                    let ty = self.read(evaluator, |inner| {
                        inner.value_of_node(&pattern, SELF, false).ty
                    });
                    if ty == DataType::Error {
                        return Err(());
                    }
                    if ty != DataType::String && !ty.is_integral() {
                        return fail(
                            evaluator,
                            pattern.text_range(),
                            format!(
                                "an arm of a `case` beside a string {beside}, and this is a {ty}"
                            ),
                        );
                    }
                }
                items.push(item);
            }
        }
        let selector_range = selector.text_range();
        let selector = self
            .read(evaluator, |inner| inner.eval(selector, SELF, true))
            .value;
        let Some(selector) = selector else {
            return fail(
                evaluator,
                selector_range,
                "the selector of a `case` is not a constant",
            );
        };
        for item in items {
            for pattern in item.patterns() {
                let candidate = self
                    .read(evaluator, |inner| inner.eval(&pattern, SELF, true))
                    .value;
                let Some(candidate) = candidate else {
                    return Err(());
                };
                if strings_equal(&selector, &candidate) == Some(true) {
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

    /// The variable an assignment assigns, and the selects and member names
    /// it names in it, in source order.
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
        self.variable_of(evaluator, &path)
    }

    /// The variable of the frame a path names, and the selects and member
    /// names after the variable's own name, in source order. Only a
    /// variable of the function, its name or a member or an element of one
    /// can be written; a hierarchical name is not read, and a constant of
    /// the scope is not the function's to assign.
    fn variable_of(
        &self,
        evaluator: &mut Evaluator<'_>,
        path: &ast::PathExpr,
    ) -> Result<(String, Vec<SyntaxNode>), ()> {
        let at = path.syntax().text_range();
        let segments: Vec<String> = path.segments().collect();
        let name = match segments.as_slice() {
            [name] => name,
            // A member of a local, as `s.x`, or of an element of one, as
            // `a[0].x`, is assigned through the local.
            [base, _, ..]
                if matches!(
                    self.bindings.get(identifier_key(base)),
                    Some(Local::Variable(..) | Local::FunctionResult(..))
                ) =>
            {
                base
            }
            _ => {
                return report(
                    evaluator,
                    at,
                    "a constant function shall not assign a hierarchical name",
                );
            }
        };
        if !matches!(
            self.bindings.get(identifier_key(name)),
            Some(Local::Variable(..) | Local::FunctionResult(..))
        ) {
            return report(evaluator, at, invalid_target(name));
        }
        // The selects and member names after the variable's own name.
        let steps = value_selections(path.syntax(), 1)
            .collect::<Result<_, _>>()
            .map_err(|(range, message)| evaluator.diags.error(range, message))?;
        Ok((name.clone(), steps))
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
        let (name, steps) = self.target(evaluator, &lvalue)?;
        let operator = assignment
            .syntax()
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find_map(|token| token.kind().compound_assignment_operator());
        let (ty, path) = self.selection_path(evaluator, &name, &steps)?;
        let reaches = path.reaches();
        let new = if let Some(operator) = operator {
            let current = if reaches {
                self.selected_value(evaluator, &name, &path, range)?
            } else if let Some(default) = Value::initial(&ty) {
                // An invalid array index reads the element type's default.
                default
            } else {
                return fail(
                    evaluator,
                    lvalue.syntax().text_range(),
                    "the left-hand side of the assignment is not a value",
                );
            };
            let rhs = SyntaxElement::Node(value);
            self.read(evaluator, |inner| {
                inner.assignment_operator(
                    operator,
                    Operand::Value(&ty, Some(&current), lvalue.syntax().text_range()),
                    Operand::Expression(&rhs),
                    &ty,
                    true,
                )
            })?
            .ok_or(())?
        } else {
            self.value_of(evaluator, &value, Some(&ty))?
        };
        // Evaluate the right-hand side even when no element takes the result.
        if reaches {
            self.store(evaluator, &name, &path, new, lvalue.syntax().text_range())
        } else {
            Ok(Flow::Next)
        }
    }

    /// A statement that calls a method of a string that writes the string
    /// it is called on: `putc`, `itoa`, `hextoa`, `octtoa`, `bintoa` or
    /// `realtoa` (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15). The string
    /// is the variable the call names, or an element of one of its arrays
    /// or a member of one of its structs, and it takes the text the method
    /// writes. The arguments are read as those of any method are. A
    /// receiver that is no variable of the function is reported as the
    /// left-hand side of an assignment is, and an index that names no
    /// element gives nothing a value, after the arguments are read.
    /// `Ok(None)` when the call is not one.
    fn string_method(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
    ) -> Result<Option<Flow>, ()> {
        let Some(callee) = call.callee() else {
            return Ok(None);
        };
        let Some(method) = dotted_method_name(&callee) else {
            return Ok(None);
        };
        let Some(writing) = writing_method(&method) else {
            return Ok(None);
        };
        // What stands before the method's own name names the string.
        let (name, mut steps) = self.variable_of(evaluator, &callee)?;
        steps.pop();
        let (ty, path) = self.selection_path(evaluator, &name, &steps)?;
        if ty != DataType::String {
            return report(
                evaluator,
                method.text_range(),
                format!(
                    "`{}` is not a method of a value of type `{ty}`",
                    method.text()
                ),
            );
        }
        let at = callee.syntax().text_range();
        let args = self
            .read(evaluator, |inner| {
                inner.method_arguments(Method::String(writing), call, true)
            })
            .map_err(|_| ())?;
        if !path.reaches() {
            return Ok(Some(Flow::Next));
        }
        let current = self.selected_value(evaluator, &name, &path, at)?;
        let Value::Str(bytes) = &current else {
            return Err(());
        };
        let written = Value::Str(string_written(writing, bytes, &args));
        self.store(evaluator, &name, &path, written, at)
            .map(|_| Some(Flow::Next))
    }

    /// Reports a deferred or invalid method in a statement on a local
    /// array. Supported methods fall through to the ordinary call handling.
    fn array_method(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
    ) -> Result<bool, ()> {
        let Some(method) = dotted_method_name(callee) else {
            return Ok(false);
        };
        let segments: Vec<String> = callee.segments().collect();
        let [base, _, ..] = segments.as_slice() else {
            return Ok(false);
        };
        if !matches!(
            self.bindings.get(identifier_key(base)),
            Some(Local::Variable(..) | Local::FunctionResult(..))
        ) {
            return Ok(false);
        }
        let steps = value_selections(callee.syntax(), 1)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|(range, message)| evaluator.diags.error(range, message))?;
        let (ty, _) = self.selection_path(evaluator, base, &steps[..steps.len() - 1])?;
        let text = identifier_key(method.first_token_text().unwrap_or_default());
        if ty.array().is_none() || method_of(&ty, text).is_some() {
            return Ok(false);
        }
        if let Some(construct) = deferred_array_method(&ty, text) {
            evaluator.diags.unsupported(method.text_range(), construct);
        } else {
            evaluator.diags.error(
                method.text_range(),
                format!("`{text}` is not a method of a value of type `{ty}`"),
            );
        }
        Ok(true)
    }

    /// Resolve each select and each member name once, using the type the
    /// ones before it give: an element of an unpacked array, a member of a
    /// struct, then the bits of the integral value they lead to. A member of
    /// a packed struct is a part select of its bits. An index outside the
    /// declared range, past the elements a dynamic array or a queue holds,
    /// or one with an `x` or a `z`, names no element, and the target reaches
    /// none.
    fn selection_path(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        steps: &[SyntaxNode],
    ) -> Result<(DataType, Target), ()> {
        let mut ty = self.binding(name).and_then(Binding::ty).ok_or(())?.clone();
        let mut path = Target::default();
        // The value the parts so far reach: an index of a dynamic array or a
        // queue names an element only while the value holds one there (IEEE
        // 1800-2017 §7.5.1, §7.10.1).
        let mut reached = self.binding(name).and_then(Binding::value);
        for step in steps {
            let member = step.kind() == SyntaxKind::PATH_NAME;
            if !member
                && ty.array().is_some_and(|array| {
                    matches!(
                        array.dims.first(),
                        Some(ArrayDimension::Any | ArrayDimension::Associative(_))
                    )
                })
            {
                evaluator.diags.unsupported(
                    step.text_range(),
                    format!(
                        "an element write to the associative array `{name}` of type `{ty}` \
                         in a constant function"
                    ),
                );
                return Err(());
            }
            let selected = self
                .read(evaluator, |inner| {
                    if member {
                        inner.member_selection(&ty, step)
                    } else {
                        inner.selection(&ty, step, true)
                    }
                })
                .map_err(|_| ())?;
            match selected {
                Selected::Bits(selection, selected_type) => {
                    path.bits.push(selection);
                    ty = selected_type;
                }
                Selected::Element(position) => {
                    let unfixed = matches!(
                        ty.array().and_then(|array| array.dims.first()),
                        Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. })
                    );
                    // The index just past the last element of a queue names
                    // the place of a new one, for the last select of a write
                    // or for one followed only by selects of the bits of a
                    // packed element (IEEE 1800-2017 §7.10.2); an index past
                    // it, and any other index past a dynamic array, names
                    // none.
                    let element = ty.array().map(|array| array.element_type());
                    let appends = matches!(
                        ty.array().and_then(|array| array.dims.first()),
                        Some(ArrayDimension::Queue { bound })
                            if (step == steps.last().expect("a step")
                                || element.as_ref().is_some_and(|e| e.bit_width().is_some()))
                                && bound.is_none_or(|bound| {
                                    reached_len(&reached).is_some_and(|len| (len as i128) <= bound)
                                })
                    );
                    let position = match (position, reached) {
                        (Some(position), Some(Value::Array(elements))) if unfixed => {
                            path.append = appends && position == elements.len();
                            if path.append {
                                path.appended = element;
                            }
                            (position < elements.len() || path.append).then_some(position)
                        }
                        (position, _) => position,
                    };
                    path.parts.push(Part::Element(position));
                    ty = ty.array().expect("an array").element_type();
                }
                Selected::Member(index, member_type) => {
                    path.parts.push(Part::Member(index));
                    ty = member_type;
                }
                Selected::StringByte(index) => {
                    path.parts.push(Part::StringByte(index));
                    ty = DataType::Vector(VectorType::scalar(ElementType::Byte));
                }
            }
            reached = reached.and_then(|value| match (path.parts.last(), value) {
                (Some(Part::Element(Some(position))), Value::Array(elements)) => {
                    elements.get(*position)
                }
                (Some(Part::Member(index)), Value::Struct(members)) => members.get(*index),
                _ => None,
            });
        }
        Ok((ty, path))
    }

    fn selected_value(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        path: &Target,
        range: TextRange,
    ) -> Result<Value, ()> {
        if path.append {
            let initial = path
                .appended
                .as_ref()
                .and_then(Value::initial)
                .ok_or_else(|| {
                    evaluator
                        .diags
                        .error(range, "the queue element has no default constant value");
                })?;
            return if path.bits.is_empty() {
                Ok(initial)
            } else {
                path.read_bits(initial)
            };
        }
        let Some(mut value) = self.binding(name).and_then(Binding::value) else {
            return report(
                evaluator,
                range,
                "the left-hand side of the assignment is not a value",
            );
        };
        for part in &path.parts {
            value = match (part, value) {
                (Part::Element(Some(position)), Value::Array(elements)) => {
                    elements.get(*position).ok_or(())?
                }
                (Part::Member(index), Value::Struct(members)) => members.get(*index).ok_or(())?,
                (Part::StringByte(index), Value::Str(bytes)) => {
                    let (bits, sign) = string_byte(bytes, *index);
                    return path.read_bits(Value::Int(bits, sign));
                }
                _ => return Err(()),
            };
        }
        path.read_bits(value.clone())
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
        let (name, steps) = self.target(evaluator, lvalue)?;
        let (ty, path) = self.selection_path(evaluator, &name, &steps)?;
        let reaches = path.reaches();
        // A missing element still has a type for the operator to check.
        let selected = reaches
            .then(|| self.selected_value(evaluator, &name, &path, range))
            .transpose()?;
        let one = reaches.then(|| Value::int(1, ty.bit_width().unwrap_or(32), Sign::Unsigned));
        let new = evaluator.assignment_operator(
            kind,
            Operand::Value(&ty, selected.as_ref(), range),
            Operand::Value(&ty, one.as_ref(), range),
            &ty,
            reaches,
        )?;
        if reaches {
            self.store(
                evaluator,
                &name,
                &path,
                new.ok_or(())?,
                lvalue.syntax().text_range(),
            )
        } else {
            Ok(Flow::Next)
        }
    }

    /// Stores the converted value in a whole variable, in the element of one
    /// of its arrays or the member of one of its structs that the selects
    /// and member names reach, or in the packed select of one.
    fn store(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        path: &Target,
        value: Value,
        range: TextRange,
    ) -> Ran {
        let Some(Local::Variable(binding, size) | Local::FunctionResult(binding, size)) =
            self.bindings.get_mut(identifier_key(name))
        else {
            return Err(());
        };
        let Binding::Value { ty, value: slot } = binding else {
            return Err(());
        };
        if path.parts.is_empty() {
            // The variable itself, whole or in the bits the selects name.
            if path.bits.is_empty() {
                *size = None;
                *slot = Some(value);
            } else {
                let Some(Value::Int(base, _)) = slot else {
                    return Err(());
                };
                Selection::store(&path.bits, base, value.bits().ok_or(())?);
            }
            return Ok(Flow::Next);
        }
        // A part of one of the variable's aggregates. The callers return
        // before a target that reaches no element is stored.
        let Some(mut current) = slot.as_mut() else {
            let aggregate = if ty.array().is_some() {
                "array"
            } else {
                "struct"
            };
            let message = if let Some(width) = ty
                .value_bits()
                .filter(|&width| width > u128::from(MAX_WIDTH))
            {
                format!(
                    "the {aggregate} `{name}` needs {width} bits, exceeding the constant value limit of {MAX_WIDTH} bits"
                )
            } else {
                format!("the {aggregate} `{name}` has no constant value to update")
            };
            return fail(evaluator, range, message);
        };
        // Only a string or an aggregate replacement can change the size of
        // a fixed-size array, but any element appended to a variable-size
        // one grows it. Count the enclosing array once, then charge each
        // changed element.
        if size.is_none()
            && (ty.value_bits().is_none()
                || matches!(value, Value::Str(_) | Value::Array(_) | Value::Struct(_)))
        {
            *size = Some(AggregateSize::of(ty, current));
        }
        // The type of the part reached, to charge a value at its own width.
        let mut reached_ty = ty.clone();
        for part in &path.parts {
            let inner_ty = match part {
                Part::Element(_) => reached_ty.array().map(|array| array.element_type()),
                Part::Member(index) => match &reached_ty {
                    DataType::Struct(record) => record.members.get(*index).map(|m| m.ty.clone()),
                    _ => None,
                },
                Part::StringByte(_) => None,
            };
            reached_ty = inner_ty.unwrap_or(DataType::Error);
            current = match (part, current) {
                // An index that names no element gives nothing a value.
                (Part::Element(None), _) => return Ok(Flow::Next),
                (Part::Element(Some(position)), Value::Array(elements)) => {
                    // The place just past the last element of a queue takes
                    // a new one.
                    if *position == elements.len() {
                        // Selects of the bits of the new element write into
                        // its default value.
                        let value = if path.bits.is_empty() {
                            value
                        } else {
                            let Some(Value::Int(mut base, sign)) =
                                path.appended.as_ref().and_then(Value::initial)
                            else {
                                return Err(());
                            };
                            Selection::store(&path.bits, &mut base, value.bits().ok_or(())?);
                            Value::Int(base, sign)
                        };
                        if let Some(size) = size {
                            let grown = size.bits.saturating_add(
                                value.unaccounted_bits_of(&reached_ty, size.declared),
                            );
                            if let Err(message) = checked_total(grown, "the constant") {
                                return fail(evaluator, range, message);
                            }
                            size.bits = grown;
                        }
                        elements.push(value);
                        return Ok(Flow::Next);
                    }
                    elements.get_mut(*position).ok_or(())?
                }
                (Part::Member(index), Value::Struct(members)) => {
                    members.get_mut(*index).ok_or(())?
                }
                (Part::StringByte(index), Value::Str(bytes)) => {
                    let (mut byte, _) = string_byte(bytes, *index);
                    Selection::store(&path.bits, &mut byte, value.bits().ok_or(())?);
                    putc(bytes, *index, byte.to_u64().ok_or(())? as u8);
                    return Ok(Flow::Next);
                }
                _ => return Err(()),
            };
        }
        if path.bits.is_empty() {
            if let Some(size) = size {
                if let Err(message) = size.replace(&reached_ty, current, &value) {
                    return fail(evaluator, range, message);
                }
            }
            *current = value;
        } else {
            let Value::Int(base, _) = current else {
                return Err(());
            };
            Selection::store(&path.bits, base, value.bits().ok_or(())?);
        }
        Ok(Flow::Next)
    }
}

/// The number of elements of an array value.
fn reached_len(value: &Option<&Value>) -> Option<usize> {
    match value {
        Some(Value::Array(elements)) => Some(elements.len()),
        _ => None,
    }
}

/// The width reserved for an aggregate and its stored payload.
struct AggregateSize {
    bits: u128,
    /// Whether a declared width was reserved.
    declared: bool,
}

impl AggregateSize {
    fn of(ty: &DataType, value: &Value) -> Self {
        let declared = ty.value_bits();
        Self {
            bits: declared.unwrap_or(0) + value.unaccounted_bits_of(ty, declared.is_some()),
            declared: declared.is_some(),
        }
    }

    fn replace(&mut self, ty: &DataType, old: &Value, new: &Value) -> Result<(), String> {
        let retained = self.bits - old.unaccounted_bits_of(ty, self.declared);
        let bits = retained + new.unaccounted_bits_of(ty, self.declared);
        checked_total(bits, "the constant")?;
        self.bits = bits;
        Ok(())
    }
}

/// What the nested loops of one `foreach` share.
struct Loops<'a> {
    statement: &'a ast::ForeachStmt,
    /// One slot of the header, in order.
    slots: Vec<Slot>,
    range: TextRange,
}

/// A slot of the header of a `foreach` as it is run.
enum Slot {
    /// An empty slot: its dimension is skipped.
    Skipped,
    /// The name of a loop variable, and the range of the dimension it
    /// iterates.
    Variable(SyntaxNode, Range),
}

/// A loop variable of a `foreach`, an `int` that holds `index`.
fn loop_variable(index: i128) -> Local {
    Local::Variable(
        Binding::Value {
            ty: DataType::int(),
            value: Some(Value::int(index, 32, Sign::Signed)),
        },
        None,
    )
}

/// The slots between the brackets of the header of a `foreach`, in order:
/// the name written in each, or `None` for an empty one, which skips its
/// dimension.
fn loop_variable_slots(syntax: &SyntaxNode) -> Vec<Option<SyntaxNode>> {
    let mut slots = Vec::new();
    // Whether the next name opens a slot of its own.
    let mut open = true;
    let mut header = false;
    for element in syntax.children_with_tokens() {
        match element.kind() {
            SyntaxKind::LBRACKET if !header => header = true,
            SyntaxKind::RBRACKET if header => break,
            SyntaxKind::NAME if header => {
                slots.push(element.into_node());
                open = false;
            }
            SyntaxKind::COMMA if header => {
                if open {
                    slots.push(None);
                }
                open = true;
            }
            _ => {}
        }
    }
    slots
}

/// One dimension a loop variable of a `foreach` iterates.
enum Iterated {
    /// A fixed number of elements, from the left bound of the range to its
    /// right bound.
    Fixed(Range),
    /// As many elements as the array holds: `[]`, `[$]` or `[*]` (IEEE
    /// 1800-2017 §12.7.5).
    Values(Values),
}

/// An array whose elements are counted, not declared: a dynamic array, a
/// queue or an associative array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Values {
    Dynamic,
    Queue,
    Associative,
}

impl std::fmt::Display for Values {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Dynamic => "dynamic array",
            Self::Queue => "queue",
            Self::Associative => "associative array",
        })
    }
}

/// The dimensions a `foreach` over a value of `ty` iterates, outermost
/// first: the unpacked dimensions of an array, then the packed dimensions
/// of its element, where an integer atom type has the implicit range of its
/// width and an enum the range of its base (IEEE 1800-2017 §6.3.2, §7.4,
/// §12.7.5). A struct, a real and a string have none.
fn foreach_dimensions(ty: &DataType) -> Vec<Iterated> {
    let mut dimensions = Vec::new();
    let mut base = ty;
    while let DataType::Array(array) = base {
        dimensions.extend(array.dims.iter().map(|dim| match dim {
            ArrayDimension::Fixed(range) => Iterated::Fixed(*range),
            ArrayDimension::Dynamic => Iterated::Values(Values::Dynamic),
            ArrayDimension::Queue { .. } => Iterated::Values(Values::Queue),
            ArrayDimension::Any | ArrayDimension::Associative(_) => {
                Iterated::Values(Values::Associative)
            }
        }));
        base = &array.element;
    }
    match base {
        DataType::Vector(vector) => {
            dimensions.extend(vector.matching_ranges().map(Iterated::Fixed));
        }
        DataType::PackedArray(array) => {
            dimensions.extend(array.dims.iter().copied().map(Iterated::Fixed));
            dimensions.extend(foreach_dimensions(&array.element));
        }
        DataType::Enum(enumeration) => dimensions.extend(foreach_dimensions(&enumeration.base)),
        _ => {}
    }
    dimensions
}

/// The selects of the left-hand side of an assignment in a constant
/// function: the elements of the unpacked arrays and the members of the
/// unpacked structs it descends through, in source order, then the bits of
/// the integral value they lead to. An element that is `None` names no
/// element: an index outside the declared range, or one with an `x` or a
/// `z`, gives no element a value (IEEE 1800-2017 §11.5.1).
#[derive(Default)]
struct Target {
    parts: Vec<Part>,
    bits: Vec<Selection>,
    /// The last select writes a new element at the end of a queue.
    append: bool,
    /// The type of that new element.
    appended: Option<DataType>,
}

/// A step of the left-hand side of an assignment through an aggregate value
/// of a constant function.
enum Part {
    /// An element of an unpacked array at its position in the declared
    /// range; `None` where an index names no element.
    Element(Option<usize>),
    /// A member of an unpacked struct at its index among the declared
    /// members.
    Member(usize),
    /// A character of a string. Only packed selects can follow it.
    StringByte(Option<i128>),
}

impl Target {
    fn read_bits(&self, mut value: Value) -> Result<Value, ()> {
        for selection in &self.bits {
            value = selection.read(value.bits().ok_or(())?);
        }
        Ok(value)
    }

    /// Whether every select names an element, a member or bits of the
    /// variable.
    fn reaches(&self) -> bool {
        self.parts
            .iter()
            .all(|part| !matches!(part, Part::Element(None)))
    }
}

fn invalid_target(name: &str) -> String {
    format!("a constant function shall only assign its own variables, its arguments and its name, and `{name}` is none of them")
}

/// The call a statement `void'( call );` makes: the expression of the
/// statement is a cast to `void` of a call, whose value is done without
/// (IEEE 1800-2017 §6.24, §13.4). `None` for any other expression.
fn void_call(statement: &ast::ExprStmt) -> Option<ast::Call> {
    let cast = ast::CastExpr::cast(
        statement
            .syntax()
            .child_node(SyntaxKind::EXPR)?
            .child_node(SyntaxKind::CAST_EXPR)?,
    )?;
    if cast.type_text() != Some("void") {
        return None;
    }
    let paren = cast.expression()?;
    let Unwrapped::Node(inner) = Evaluator::unwrap(&ast::ParenExpr::cast(paren)?.inner()?) else {
        return None;
    };
    ast::Call::cast(inner)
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
