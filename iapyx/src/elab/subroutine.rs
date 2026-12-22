//! Tasks and functions (IEEE 1364-2005 clause 10; IEEE 1800 clause 13):
//! what a declaration elaborates to, how a call binds its arguments to the
//! subroutine it names, and `return`.

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode};

use super::decl::inherits_port_type;
use super::decl::View;
use super::{direction_of, plan, Ctx, Elaborator, JumpScope, NonValueName};
use crate::design::{
    Argument, Callee, Code, Const, Direction, Expr, ExprId, ExprKind, Initializer, Loc, ObjKind,
    Object, ObjectId, Scope, ScopeId, Section, Select, Stmt, StmtKind, Subroutine, SubroutineId,
    SubroutineKind,
};
use crate::elab::Diagnostic;
use crate::typing::scope::identifier_key;
use crate::typing::{ArrayDimension, DataType, Range};

/// A task or a function whose declaration elaboration read. Its body is
/// lowered once every subroutine of the scope is declared, so that a body
/// can call one written after it.
pub(crate) struct Declared {
    pub id: SubroutineId,
    /// The scope of its arguments and of the variables its body declares.
    pub own: ScopeId,
    /// Calls in automatic initializers become reachable with this subroutine.
    initializer_calls: HashSet<SubroutineId>,
}

/// A declared subroutine whose initializers are not lowered yet.
pub(crate) struct PendingInitializers {
    id: SubroutineId,
    /// The declaration, which places it among the items of the scope.
    pub node: SyntaxNode,
    initializers: Vec<VariableInitializer>,
}

/// A variable declaration assignment awaiting expression lowering.
struct VariableInitializer {
    object: ObjectId,
    declaration: SyntaxNode,
    value: SyntaxNode,
}

/// One formal argument as its declaration writes it.
struct Formal {
    name: String,
    direction: Direction,
    view: View,
    /// A direction declaration with an implicit type can be completed by
    /// a separate variable declaration.
    can_complete: bool,
    /// The default value the header writes for an input (IEEE 1800
    /// §13.5.4), read as IEEE 1800.
    default: Option<SyntaxNode>,
}

/// One actual argument of a call.
struct Actual {
    /// The name of a named argument, `.b(x)`.
    name: Option<String>,
    /// The expression written, `None` for an argument the call leaves out:
    /// an empty one, `,`, `.b()`, or the comma that ends the list, `(a,)`.
    expr: Option<ExprId>,
    loc: Loc,
}

/// Whether a declaration is a task, and what its header says.
struct Header {
    name: Option<String>,
    /// The lifetime keyword written in the header.
    lifetime: Option<&'static str>,
    task: bool,
    /// The arguments an ANSI-style header lists; `None` when the
    /// arguments are declared in the body.
    ports: Option<ast::ArgList>,
}

impl Header {
    fn read(node: &SyntaxNode) -> Self {
        let lifetime = node
            .children_with_tokens()
            .take_while(|element| element.kind() != NAME)
            .find_map(|element| match element.kind() {
                KW_automatic => Some("automatic"),
                KW_static => Some("static"),
                _ => None,
            });
        let ports = node.child_node(ARG_LIST).map(ast::ArgList::from_syntax);
        if node.kind() == TASK_DECL {
            let decl = ast::TaskDecl::from_syntax(node.clone());
            Self {
                name: decl.name().map(str::to_owned),
                lifetime,
                task: true,
                ports,
            }
        } else {
            let decl = ast::FunctionDecl::from_syntax(node.clone());
            Self {
                name: decl.name().map(str::to_owned),
                lifetime,
                task: false,
                ports,
            }
        }
    }
}

/// The later of two positions, then the earlier.
fn later_of(a: Loc, b: Loc) -> (Loc, Loc) {
    if (b.unit, b.start) < (a.unit, a.start) {
        (a, b)
    } else {
        (b, a)
    }
}

impl Elaborator<'_> {
    /// Declares each task and function of the scope (IEEE 1364-2005
    /// clause 10; IEEE 1800 clause 13): its name in the scope, and a scope
    /// of its own holding the variable a function returns its result
    /// through, its arguments and the variables its body declares. The
    /// names in the body resolve as a process's do, inside that scope.
    pub(crate) fn declare_subroutines(
        &mut self,
        ctx: Ctx,
        items: &[ast::GenerateKind],
    ) -> Vec<PendingInitializers> {
        let nodes: Vec<SyntaxNode> = items
            .iter()
            .filter_map(|item| match item {
                ast::GenerateKind::Item(ast::Item::Function(decl)) => Some(decl.syntax().clone()),
                ast::GenerateKind::Item(ast::Item::Task(decl)) => Some(decl.syntax().clone()),
                _ => None,
            })
            .collect();
        nodes
            .into_iter()
            .filter_map(|node| self.declare_subroutine(ctx, &node))
            .collect()
    }

    fn declare_subroutine(&mut self, ctx: Ctx, node: &SyntaxNode) -> Option<PendingInitializers> {
        self.refuse_verilog_2005_defaults(node);
        self.refuse_verilog_2005_initializers(node);
        // A diagnostic of the declaration waits until a call reaches the
        // subroutine; a declaration nothing declares is reported at once.
        self.deferring = Some(Vec::new());
        let declared = self.declare_subroutine_declaration(ctx, node);
        let held = self.deferring.take().expect("deferring");
        match declared {
            Some((id, initializers, startup)) => {
                self.deferred.insert(id, held);
                // What a startup initializer needs is reported whether or
                // not a call reaches the subroutine.
                for diagnostic in startup {
                    self.report(diagnostic);
                }
                Some(PendingInitializers {
                    id,
                    node: node.clone(),
                    initializers,
                })
            }
            None => {
                for diagnostic in held {
                    self.report(diagnostic);
                }
                None
            }
        }
    }

    /// Read as Verilog-2005, a default value of an argument is a syntax
    /// error at the default: the grammar of a port of a task or a function
    /// gives none (IEEE 1364-2005 A.2.4, A.2.5; IEEE 1800 A.2.4, A.2.5),
    /// as Icarus Verilog refuses it where Verilator reads it. The parser
    /// reads it as an expression after the name of the port. It is the
    /// program's error and not the call's, so it is reported at once,
    /// whether or not a call reaches the subroutine.
    fn refuse_verilog_2005_defaults(&mut self, node: &SyntaxNode) {
        if node.language().is_systemverilog() {
            return;
        }
        for port in node.descendants().filter(|port| port.kind() == TF_PORT) {
            if let Some(written) = ast::exprs(&port).last() {
                let at = self.loc(&written);
                self.error(
                    Code::Syntax,
                    at,
                    "a default value of an argument requires SystemVerilog (IEEE 1364-2005 \
                     A.2.4, A.2.5; IEEE 1800 A.2.4, A.2.5)"
                        .to_owned(),
                );
            }
        }
    }

    /// Read as Verilog-2005, a variable declaration assignment in a task
    /// or a function is a syntax error at its `=`: a task and a function
    /// declare their variables as a block does, and the grammar of a
    /// block item gives no assignment (IEEE 1364-2005 A.2.4), as Icarus
    /// Verilog refuses it where Verilator reads it. It is the program's
    /// error and not the call's, so it is reported at once, whether or not
    /// a call reaches the subroutine. The initializers of a block inside
    /// the body are refused as the body is lowered.
    fn refuse_verilog_2005_initializers(&mut self, node: &SyntaxNode) {
        if node.language().is_systemverilog() {
            return;
        }
        for item in node
            .child_nodes(BLOCK_ITEM)
            .filter_map(|item| item.child_node(VAR_DECL))
            .flat_map(|decl| decl.child_nodes(DECL_ITEM))
        {
            for token in item
                .children_with_tokens()
                .filter_map(SyntaxElement::into_token)
                .filter(|token| token.kind() == EQ)
            {
                self.error(
                    Code::Syntax,
                    self.token_loc(&token),
                    "a variable declaration assignment inside a task or a function requires \
                     SystemVerilog (IEEE 1364-2005 A.2.4)"
                        .to_owned(),
                );
            }
        }
    }

    /// One task or function. Its name shares the namespace of the scope
    /// with every object, block label, instance and generate block of it,
    /// so a second declaration of it is reported at the later one. The
    /// arguments are the ones the header lists, or the declarations of the
    /// body; a function's return variable takes the type its header
    /// writes, a bit when it writes none, and a function declared `void`
    /// has none. The default value of an input is lowered in the scope of
    /// the subroutine, as the body is.
    fn declare_subroutine_declaration(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
    ) -> Option<(SubroutineId, Vec<VariableInitializer>, Vec<Diagnostic>)> {
        let header = Header::read(node);
        let name_node = node.child_node(NAME);
        let Some(name) = header.name else {
            self.unsupported(
                Section::TasksFunctions,
                self.loc(node),
                "a task or a function without a name",
            );
            return None;
        };
        let loc = self.loc(&name_node?);
        let key = identifier_key(&name);
        if let Some(previous) = self
            .design()
            .lookup(ctx.scope, &name)
            .map(|id| self.design().object(id).loc)
        {
            let (later, first) = later_of(loc, previous);
            self.duplicate_object(&name, later, first);
            return None;
        }
        match self
            .non_value_names
            .get(&ctx.scope)
            .and_then(|names| names.get(key))
        {
            Some(NonValueName::Subroutine(previous)) => {
                let previous = self.design().subroutine(*previous).loc;
                let (later, first) = later_of(loc, previous);
                self.duplicate_object(&name, later, first);
                return None;
            }
            // A block label reports the shared name itself.
            Some(NonValueName::Block(_)) => return None,
            Some(_) => {
                let previous = self.hierarchy.scopes[ctx.plan_scope]
                    .other_declaration(&name)
                    .map(|declared| self.loc(&declared));
                let (later, first) =
                    previous.map_or((loc, loc), |previous| later_of(loc, previous));
                self.duplicate_object(&name, later, first);
                return None;
            }
            None => {}
        }
        let id = self.builder.reserve_subroutine();
        self.non_value_names
            .entry(ctx.scope)
            .or_default()
            .insert(key.to_owned(), NonValueName::Subroutine(id));
        let own = self.builder.add_scope(Scope {
            name: name.clone(),
            parent: Some(ctx.scope),
            instance: ctx.instance,
            objects: Vec::new(),
            loc,
        });
        let inner = Ctx {
            scope: own,
            in_process: true,
            ..ctx
        };
        let mut formals = Vec::new();
        match &header.ports {
            Some(list) => self.header_arguments(inner, list, &mut formals),
            None => self.body_arguments(inner, node, &mut formals),
        }
        let mut arguments = Vec::new();
        let mut defaults = Vec::new();
        let mut incomplete = HashMap::new();
        for formal in formals {
            let Formal {
                name,
                direction,
                view,
                can_complete,
                default,
            } = formal;
            let loc = view.loc;
            let object = self.declare(Object {
                name: name.clone(),
                scope: own,
                kind: ObjKind::Var,
                ty: view.ty,
                port: Some(direction),
                implicit: false,
                net: None,
                loc,
            });
            if let Some(object) = object {
                if can_complete {
                    incomplete.insert(object, view);
                }
                if let Some(default) = default {
                    defaults.push((arguments.len(), default));
                }
                arguments.push(Argument {
                    name,
                    direction,
                    object,
                    default: None,
                    loc,
                });
            }
        }
        let kind = if header.task {
            SubroutineKind::Task
        } else {
            let returns = self.return_view(inner, node).and_then(|view| {
                self.declare(Object {
                    name: name.clone(),
                    scope: own,
                    kind: ObjKind::Var,
                    ty: view.ty,
                    port: None,
                    implicit: false,
                    net: None,
                    loc,
                })
            });
            SubroutineKind::Function { returns }
        };
        let def = self.design().instance(ctx.instance).def;
        let inherited = header.lifetime.is_none()
            && self.modules[def.index()]
                .as_ref()
                .and_then(ast::ModuleDecl::header)
                .is_some_and(|header| {
                    header
                        .syntax()
                        .children_with_tokens()
                        .any(|part| part.kind() == KW_automatic)
                });
        let automatic = inherited || header.lifetime == Some("automatic");
        let signature_diagnostics = self.held_diagnostics();
        let returns = match kind {
            SubroutineKind::Function { returns } => returns,
            SubroutineKind::Task => None,
        };
        let (initializers, mut startup) =
            self.body_variables(inner, node, automatic, incomplete, returns);
        // Startup initializers can also name arguments and the return
        // variable, whose types were constructed before the body declarations.
        if !automatic && !initializers.is_empty() {
            startup.extend(
                self.deferring
                    .as_mut()
                    .expect("deferring")
                    .drain(..signature_diagnostics),
            );
        }
        // A default value is lowered once, in the scope of the subroutine
        // and as the body is, so it names the arguments and the variables
        // of the body as a statement of the body does (IEEE 1800
        // §13.5.4); a call that leaves the argument out passes it.
        for (index, default) in defaults {
            arguments[index].default = Some(self.lower_expr(inner, &default));
        }
        self.builder.sort_scope(own);
        self.subroutine_nodes.insert(id, node.clone());
        self.builder.set_subroutine(
            id,
            Subroutine {
                name,
                scope: ctx.scope,
                own,
                instance: ctx.instance,
                kind,
                automatic,
                arguments,
                initializers: Vec::new(),
                body: None,
                loc,
            },
        );
        Some((id, initializers, startup))
    }

    /// Lowers the initializer expressions of one subroutine where it is
    /// declared among the items of the scope. Every signature and return
    /// variable of the scope exists by then, so they can call any of its
    /// subroutines, and so does each implicit net declared above. Static
    /// initializers run before the processes start; automatic ones run
    /// with each call, so hold their diagnostics and callees until a call
    /// reaches their owner.
    pub(crate) fn lower_subroutine_initializers(
        &mut self,
        ctx: Ctx,
        pending: PendingInitializers,
    ) -> Declared {
        let PendingInitializers {
            id, initializers, ..
        } = pending;
        let mut record = self.design().subroutine(id).clone();
        let own = record.own;
        let inner = Ctx {
            scope: own,
            in_process: true,
            initializer: true,
            ..ctx
        };
        let previous_calls = if record.automatic {
            self.deferring = Some(Vec::new());
            Some(std::mem::take(&mut self.called))
        } else {
            None
        };
        self.initializer_owner = Some(id);
        record.initializers = initializers
            .into_iter()
            .map(|initializer| {
                let reports = self.report_attempts;
                let value = self.lower_expr(inner, &initializer.value);
                let quiet = reports == self.report_attempts;
                self.check_initializer_type(
                    inner,
                    id,
                    initializer.object,
                    &initializer.value,
                    value,
                    quiet,
                );
                Initializer {
                    object: initializer.object,
                    value,
                    loc: self.initializer_loc(&initializer.declaration, &initializer.value),
                }
            })
            .collect();
        self.initializer_owner = None;
        self.builder.set_subroutine(id, record);
        let initializer_calls = if let Some(previous_calls) = previous_calls {
            let held = self.deferring.take().expect("deferring");
            self.deferred.entry(id).or_default().extend(held);
            std::mem::replace(&mut self.called, previous_calls)
        } else {
            HashSet::new()
        };
        Declared {
            id,
            own,
            initializer_calls,
        }
    }

    /// A declaration assignment has the assignment compatibility rules
    /// of IEEE 1800 §6.22 and §7.6. Use the lowered object's type and the
    /// typing evaluator's runtime expression type in this lexical scope.
    /// The evaluator also finds type errors inside the expression that
    /// lowering does not; `quiet` says lowering reported nothing, so they
    /// are reported here.
    fn check_initializer_type(
        &mut self,
        ctx: Ctx,
        owner: SubroutineId,
        object: ObjectId,
        node: &SyntaxNode,
        value: ExprId,
        quiet: bool,
    ) {
        let target = self.design().r#type(self.design().object(object).ty);
        if target.is_error() || matches!(self.design().expr(value).kind, ExprKind::Unsupported) {
            return;
        }
        let target = plan::data_type(target);
        let loc = self.loc(node);
        self.check_slice_actuals(value);
        // The braces give the elements of an unpacked array (§10.10),
        // which the lowered concatenation of bits does not hold.
        if matches!(target, DataType::Array(_)) && self.is_concatenation(value) {
            self.unsupported(
                Section::TasksFunctions,
                loc,
                "an unpacked array concatenation as an initializer",
            );
            return;
        }
        let queried = self.query_initializer(ctx, owner, node, value);
        // What the evaluator does not support is not an error of the
        // source. Nor does it read a slice of an unpacked array, which
        // `check_initializer_slice` checks where it is lowered.
        if let Err(found) = &queried {
            if quiet {
                let slices = self.array_slices(value);
                for diagnostic in found {
                    let loc = diagnostic.loc.unwrap_or(loc);
                    let of_a_slice = slices.iter().any(|slice| {
                        slice.unit == loc.unit && slice.start <= loc.start && slice.end == loc.end
                    });
                    if diagnostic.code != Code::Unsupported && !of_a_slice {
                        self.error(Code::Assignment, loc, diagnostic.message.clone());
                    }
                }
            }
        }
        // Each branch of a conditional is assigned to the whole of an
        // unpacked array (§11.4.11), so each shall be compatible with it.
        let mismatch = match target {
            DataType::Array(_) => self
                .branch_types(value)
                .into_iter()
                .find(|source| target.incompatible_assignment_from(source)),
            _ => None,
        };
        if matches!(target, DataType::Array(_)) && self.has_scalar_branch(value) {
            self.error(
                Code::Assignment,
                loc,
                format!(
                    "`{}` has a branch that is not an array, and the target has type `{target}`",
                    node.text()
                ),
            );
            return;
        }
        // Only report an assignment mismatch for a known source type.
        let Some(source) = mismatch
            .or_else(|| self.source_type(value))
            .or_else(|| queried.ok())
        else {
            return;
        };
        if target.incompatible_assignment_from(&source) {
            self.error(
                Code::Assignment,
                loc,
                format!(
                    "`{}` is a value of type `{source}`, and the target has type `{target}`",
                    node.text()
                ),
            );
        }
    }

    /// The type of the whole value of an initializer. Inside a function,
    /// its name alone is the return variable and a call of it is the
    /// function, and the query gives a name one reading. A value that calls
    /// the function is read with the name as the function; one that reads
    /// the return variable too is read both ways, and what only one reading
    /// reports is not an error of the source.
    fn query_initializer(
        &self,
        ctx: Ctx,
        owner: SubroutineId,
        node: &SyntaxNode,
        value: ExprId,
    ) -> Result<DataType, Vec<Diagnostic>> {
        if !self.calls(value, owner) {
            return self.initializer_type_query(ctx, node, None);
        }
        let subroutine = self.design().subroutine(owner);
        let called = self.initializer_type_query(ctx, node, Some(&subroutine.name));
        let reads_result = matches!(
            subroutine.kind,
            SubroutineKind::Function { returns: Some(id) } if self.reads(value, id)
        );
        if !reads_result {
            return called;
        }
        match (self.initializer_type_query(ctx, node, None), called) {
            (Err(mut found), Err(other)) => {
                found.retain(|diagnostic| {
                    other.iter().any(|same| {
                        same.loc == diagnostic.loc && same.message == diagnostic.message
                    })
                });
                Err(found)
            }
            (Ok(ty), _) | (_, Ok(ty)) => Ok(ty),
        }
    }

    /// Whether the expression reads `object` by its name.
    fn reads(&self, expr: ExprId, object: ObjectId) -> bool {
        let found = self.design().expr(expr);
        matches!(found.kind, ExprKind::Ref(id) if id == object)
            || found
                .operands()
                .into_iter()
                .any(|operand| self.reads(operand, object))
    }

    /// The type of an initializer as the typing layer reads it, with the
    /// name `function` read as the function it declares.
    fn initializer_type_query(
        &self,
        ctx: Ctx,
        node: &SyntaxNode,
        function: Option<&str>,
    ) -> Result<DataType, Vec<Diagnostic>> {
        let loc = self.loc(node);
        let site = plan::Site {
            reference: Some(loc),
            in_specparam: true,
            declaration: &|name| {
                if function.is_some_and(|own| identifier_key(own) == identifier_key(name)) {
                    return None;
                }
                self.procedural_declaration(ctx, name, loc)
            },
        };
        plan::expression_type_resolved(self.hierarchy, ctx.plan_scope, node, site)
    }

    /// The type of a value that is an object, an element or a slice of one,
    /// or a call of a function.
    fn source_type(&self, value: ExprId) -> Option<DataType> {
        match &self.design().expr(value).kind {
            ExprKind::Call {
                callee: Callee::Function(id),
                ..
            } => match self.design().subroutine(*id).kind {
                SubroutineKind::Function { returns: Some(id) } => Some(plan::data_type(
                    self.design().r#type(self.design().object(id).ty),
                )),
                _ => None,
            },
            _ => self.stored_type(value),
        }
    }

    /// The known types of the branches of a conditional.
    fn branch_types(&self, value: ExprId) -> Vec<DataType> {
        match &self.design().expr(value).kind {
            ExprKind::Conditional {
                then, otherwise, ..
            } => {
                let mut types = self.branch_types(*then);
                types.extend(self.branch_types(*otherwise));
                types
            }
            _ => self.source_type(value).into_iter().collect(),
        }
    }

    /// Whether a branch of a conditional is by its form no array: a
    /// number, the result of an operator, or a select of what is none.
    fn has_scalar_branch(&self, value: ExprId) -> bool {
        let ExprKind::Conditional {
            then, otherwise, ..
        } = &self.design().expr(value).kind
        else {
            return false;
        };
        [*then, *otherwise]
            .into_iter()
            .any(|branch| match &self.design().expr(branch).kind {
                ExprKind::Const(Const::Int { .. } | Const::Fill(_) | Const::Real(_))
                | ExprKind::Unary { .. }
                | ExprKind::Binary { .. } => true,
                ExprKind::Select { base, .. } => self
                    .stored_type(*base)
                    .is_some_and(|ty| !matches!(ty, DataType::Array(_))),
                _ => self.has_scalar_branch(branch),
            })
    }

    /// A slice of an unpacked array passed to a formal argument shall be
    /// compatible with it (IEEE 1800 §7.6, §13.5). The query of the whole
    /// value does not read a slice, so it does not check this.
    fn check_slice_actuals(&mut self, value: ExprId) {
        let found = self.design().expr(value);
        let operands = found.operands();
        if let ExprKind::Call {
            callee: Callee::Function(id),
            args,
        } = &found.kind
        {
            let mut wrong = Vec::new();
            for (formal, actual) in self.design().subroutine(*id).arguments.iter().zip(args) {
                let target =
                    plan::data_type(self.design().r#type(self.design().object(formal.object).ty));
                for slice in self.slice_branches(*actual) {
                    let Some(source) = self.stored_type(slice) else {
                        continue;
                    };
                    if target.incompatible_assignment_from(&source) {
                        wrong.push((
                            self.design().expr(slice).loc,
                            format!(
                                "the argument `{}` has type `{target}`, and the slice passed to \
                                 it has type `{source}`",
                                formal.name
                            ),
                        ));
                    }
                }
            }
            for (loc, message) in wrong {
                self.error(Code::Assignment, loc, message);
            }
        }
        for operand in operands {
            self.check_slice_actuals(operand);
        }
    }

    /// The slices of unpacked arrays that can be the value of `expr`: it,
    /// or a branch of a conditional.
    fn slice_branches(&self, expr: ExprId) -> Vec<ExprId> {
        match &self.design().expr(expr).kind {
            ExprKind::Conditional {
                then, otherwise, ..
            } => {
                let mut slices = self.slice_branches(*then);
                slices.extend(self.slice_branches(*otherwise));
                slices
            }
            ExprKind::Select {
                base,
                select: Select::Part { .. } | Select::Up { .. } | Select::Down { .. },
            } if matches!(self.stored_type(*base), Some(DataType::Array(_))) => vec![expr],
            _ => Vec::new(),
        }
    }

    /// A slice of an unpacked array of fixed size has constant bounds in
    /// the direction of the array, or a constant positive width (IEEE 1800
    /// §7.4.6). Holds each constant for `stored_type`. Reports what the
    /// operands themselves get wrong too, which the query of the whole
    /// value does not reach.
    pub(super) fn check_initializer_slice(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        base: ExprId,
        bounds: &[SyntaxNode],
        operands: &[ExprId],
        indexed: bool,
    ) {
        let Some(DataType::Array(array)) = self.stored_type(base) else {
            return;
        };
        let Some(ArrayDimension::Fixed(declared)) = array.dims.first() else {
            return;
        };
        let declared = *declared;
        let loc = self.loc(node);
        let mut constants = Vec::new();
        for (position, (bound, operand)) in bounds.iter().zip(operands).enumerate() {
            if matches!(self.design().expr(*operand).kind, ExprKind::Unsupported) {
                return;
            }
            // A bound that calls the enclosing function reads its name as
            // the function, as the whole initializer does.
            let owner = self
                .initializer_owner
                .filter(|owner| self.calls(*operand, *owner));
            let function = owner.map(|owner| self.design().subroutine(owner).name.clone());
            let queried = match self.initializer_owner {
                Some(owner) => self.query_initializer(ctx, owner, bound, *operand),
                None => self.initializer_type_query(ctx, bound, None),
            };
            if let Err(found) = queried {
                let mut failed = false;
                for diagnostic in found {
                    if diagnostic.code != Code::Unsupported {
                        let loc = diagnostic.loc.unwrap_or(loc);
                        self.error(Code::Range, loc, diagnostic.message);
                        failed = true;
                    }
                }
                if failed {
                    return;
                }
            }
            // The base of an indexed part select may vary at run time.
            if indexed && position == 0 {
                continue;
            }
            let at = self.loc(bound);
            let site = plan::Site {
                reference: Some(at),
                in_specparam: true,
                declaration: &|name| {
                    if function
                        .as_ref()
                        .is_some_and(|own| identifier_key(own) == identifier_key(name))
                    {
                        return None;
                    }
                    self.procedural_declaration(ctx, name, at)
                },
            };
            let value =
                plan::expression_resolved(self.hierarchy, ctx.plan_scope, bound, None, site)
                    .value
                    .to_i128()
                    .or_else(|| self.bits_of_operand(*operand));
            let Some(value) = value else {
                self.error(
                    Code::Range,
                    at,
                    format!(
                        "`{}` is not a constant, as the bounds and the width of a slice shall be",
                        bound.text()
                    ),
                );
                return;
            };
            self.array_constants.insert(*operand, value);
            constants.push(value);
        }
        let wrong = match constants.as_slice() {
            [width] if *width <= 0 => Some("has a width that is not positive"),
            [left, right]
                if left != right
                    && declared.left != declared.right
                    && (left > right) != (declared.left > declared.right) =>
            {
                Some("is in the reverse of the direction of the array")
            }
            _ => None,
        };
        if let Some(wrong) = wrong {
            self.error(
                Code::Range,
                loc,
                format!("the slice `{}` {wrong}", node.text()),
            );
        }
    }

    /// The value of `$bits` of an integral operand of known type. The
    /// constant evaluator also checks the body of a function the operand
    /// calls, and does not read a body that slices an unpacked array.
    fn bits_of_operand(&self, expr: ExprId) -> Option<i128> {
        let ExprKind::Call {
            callee: Callee::System(name),
            args,
        } = &self.design().expr(expr).kind
        else {
            return None;
        };
        let [operand] = args.as_ref() else {
            return None;
        };
        let ty = self.source_type(*operand).filter(DataType::is_integral)?;
        if name.trim_start_matches('$') != "bits" {
            return None;
        }
        ty.value_bits()?.try_into().ok()
    }

    /// Where the slices of unpacked arrays in an expression are.
    fn array_slices(&self, expr: ExprId) -> Vec<Loc> {
        let found = self.design().expr(expr);
        let mut slices = Vec::new();
        if let ExprKind::Select {
            base,
            select: Select::Part { .. } | Select::Up { .. } | Select::Down { .. },
        } = &found.kind
        {
            if matches!(self.stored_type(*base), Some(DataType::Array(_))) {
                slices.push(found.loc);
            }
        }
        for operand in found.operands() {
            slices.extend(self.array_slices(operand));
        }
        slices
    }

    /// Whether the expression calls `function`.
    fn calls(&self, expr: ExprId, function: SubroutineId) -> bool {
        let found = self.design().expr(expr);
        matches!(
            &found.kind,
            ExprKind::Call { callee: Callee::Function(id), .. } if *id == function
        ) || found
            .operands()
            .into_iter()
            .any(|operand| self.calls(operand, function))
    }

    /// Whether the value is written in braces, or a branch of it is.
    fn is_concatenation(&self, expr: ExprId) -> bool {
        match &self.design().expr(expr).kind {
            ExprKind::Concat(_) | ExprKind::Replicate { .. } => true,
            ExprKind::Conditional {
                then, otherwise, ..
            } => self.is_concatenation(*then) || self.is_concatenation(*otherwise),
            _ => false,
        }
    }

    /// The type of an object, or of the elements or the slice a select of
    /// an unpacked array of fixed size takes from one (§7.4.5, §7.4.6).
    fn stored_type(&self, expr: ExprId) -> Option<DataType> {
        match &self.design().expr(expr).kind {
            ExprKind::Ref(id) => Some(plan::data_type(
                self.design().r#type(self.design().object(*id).ty),
            )),
            ExprKind::Select { base, select } => {
                let DataType::Array(mut array) = self.stored_type(*base)? else {
                    return None;
                };
                let ArrayDimension::Fixed(_) = array.dims.first()? else {
                    return None;
                };
                let constant = |expr: &ExprId| self.design_constant(*expr);
                let length = match select {
                    Select::Bit(_) => return Some(array.element_type()),
                    Select::Part { left, right } => constant(left)?
                        .checked_sub(constant(right)?)?
                        .checked_abs()?
                        .checked_add(1)?,
                    Select::Up { width, .. } | Select::Down { width, .. } => constant(width)?,
                };
                array.dims[0] = ArrayDimension::Fixed(Range {
                    left: 0,
                    right: length.checked_sub(1).filter(|right| *right >= 0)?,
                });
                Some(DataType::Array(array))
            }
            _ => None,
        }
    }

    /// The arguments an ANSI-style header lists (IEEE 1364-2001 §10.2.1,
    /// §10.3.1; IEEE 1800 §13.3): each with the direction it writes, or
    /// that of the argument before it, and `input` for the first. A bare
    /// name inherits the whole declaration before it. The default value of
    /// an input is read (IEEE 1800 §13.5.4); one on an `output`, an
    /// `inout` or a `ref` argument is reported where it stands. Read as
    /// Verilog-2005, a default is refused with the declaration.
    fn header_arguments(&mut self, ctx: Ctx, list: &ast::ArgList, formals: &mut Vec<Formal>) {
        let mut previous: Option<(Direction, View)> = None;
        for port in list.ports() {
            let node = port.syntax();
            // Read as Verilog-2005, a port of the header is a name alone.
            let item = node.child_node(DECL_ITEM);
            let loc = item
                .as_ref()
                .and_then(|item| item.child_node(NAME))
                .or_else(|| node.child_node(NAME))
                .map_or_else(|| self.loc(node), |name| self.loc(&name));
            let mut default = port.default_value();
            let Some(name) = port.name().map(str::to_owned) else {
                self.unsupported(
                    Section::TasksFunctions,
                    self.loc(node),
                    "an argument without a name",
                );
                continue;
            };
            let direction = port
                .direction()
                .and_then(direction_of)
                .or(previous.as_ref().map(|(direction, _)| *direction))
                .unwrap_or(Direction::Input);
            if let Some(written) = &default {
                if direction != Direction::Input {
                    self.unsupported(
                        Section::TasksFunctions,
                        self.loc(written),
                        "a default value of an `output`, an `inout` or a `ref` argument",
                    );
                    default = None;
                }
            }
            let base = if inherits_port_type(node) {
                previous.as_ref().map(|(_, view)| view.clone())
            } else {
                let scan = self.scan(node);
                Some(self.view(ctx, node, &scan, None))
            };
            let item = item.unwrap_or_else(|| node.clone());
            let Some(base) = base else {
                self.unsupported(
                    Section::TasksFunctions,
                    loc,
                    "an argument with no declaration before it to inherit",
                );
                continue;
            };
            let view = self.with_unpacked(ctx, &base, &item);
            previous = Some((direction, base));
            formals.push(Formal {
                name,
                direction,
                view: View { loc, ..view },
                can_complete: false,
                default,
            });
        }
    }

    /// The direction declarations of a non-ANSI task or function (IEEE
    /// 1800 §13.3, §13.4). A separate variable declaration completes an
    /// implicit type when the body is read in declaration order.
    fn body_arguments(&mut self, ctx: Ctx, node: &SyntaxNode, formals: &mut Vec<Formal>) {
        for item in node.child_nodes(BLOCK_ITEM) {
            let mut previous: Option<(Direction, View, bool)> = None;
            for port in item.child_nodes(TF_PORT).map(ast::TfPort::from_syntax) {
                let direction = port
                    .direction()
                    .and_then(direction_of)
                    .or(previous.as_ref().map(|(direction, _, _)| *direction))
                    .unwrap_or(Direction::Input);
                let inherits = inherits_port_type(port.syntax())
                    || (!port.syntax().language().is_systemverilog()
                        && port
                            .syntax()
                            .children_with_tokens()
                            .all(|part| part.is_trivia() || part.kind() == NAME));
                let (base, can_complete) = if inherits {
                    previous
                        .as_ref()
                        .map(|(_, view, complete)| (view.clone(), *complete))
                } else {
                    None
                }
                .unwrap_or_else(|| {
                    let scan = self.scan(port.syntax());
                    let base = self.view(ctx, port.syntax(), &scan, None);
                    let implicit = !base.typed
                        && !base.reg
                        && !port
                            .syntax()
                            .children_with_tokens()
                            .any(|part| part.kind() == KW_var);
                    (base, implicit)
                });
                previous = Some((direction, base.clone(), can_complete));
                // Read as Verilog-2005, the name is a node of its own.
                let names: Vec<_> = port
                    .syntax()
                    .child_nodes(DECL_ITEM)
                    .filter_map(|decl| Some((decl.clone(), decl.child_node(NAME)?)))
                    .chain(
                        port.syntax()
                            .child_nodes(NAME)
                            .map(|name| (name.clone(), name)),
                    )
                    .collect();
                for (decl, name_node) in names {
                    let name = name_node.first_token_text().unwrap_or_default().to_owned();
                    let loc = self.loc(&name_node);
                    let view = self.with_unpacked(ctx, &base, &decl);
                    formals.push(Formal {
                        name,
                        direction,
                        view: View { loc, ..view },
                        can_complete,
                        default: None,
                    });
                }
            }
        }
    }

    /// Resolves the shared type once for the declarators of this declaration.
    fn declaration_views(&mut self, ctx: Ctx, decl: &SyntaxNode) -> Vec<(String, View)> {
        let mut base = None;
        decl.child_nodes(DECL_ITEM)
            .filter_map(|item| {
                let name_node = item.child_node(NAME)?;
                let name = name_node.first_token_text()?;
                let base = base.get_or_insert_with(|| self.view(ctx, decl, &self.scan(decl), None));
                let view = self.with_unpacked(ctx, base, &item);
                let loc = self.loc(&name_node);
                Some((name.to_owned(), View { loc, ..view }))
            })
            .collect()
    }

    /// The variables and events the body declares. A variable declaration
    /// may complete an implicitly typed non-ANSI argument or name the return
    /// variable of a function, and its initializer is then that of the existing
    /// object; on a `ref` argument it is not supported. A second variable
    /// declaration is a duplicate. An initializer is read as IEEE 1800 and
    /// returned with the variable it initializes, to be lowered in the
    /// scope of the subroutine; read as Verilog-2005 it is refused with
    /// the declaration. Anything else a block item may declare is
    /// reported where it stands.
    ///
    /// Also returns the diagnostics of the declarations that cannot wait
    /// for a call. A `static` subroutine with an initializer applies it at
    /// startup, so those of its variables and parameters, which the
    /// initializer can target or name, are reported. So are those of an
    /// initialized variable written `static`, whose initializer runs at
    /// startup whatever the lifetime of its subroutine.
    fn body_variables(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        automatic: bool,
        mut incomplete: HashMap<ObjectId, View>,
        returns: Option<ObjectId>,
    ) -> (Vec<VariableInitializer>, Vec<Diagnostic>) {
        let mut initializers = Vec::new();
        let mut declarations = Vec::new();
        let mut startup = Vec::new();
        let mut declared_variables = HashSet::new();
        for item in node.child_nodes(BLOCK_ITEM) {
            let Some(decl) = item.children().next() else {
                continue;
            };
            let loc = self.loc(&item);
            let held = self.held_diagnostics();
            match decl.kind() {
                VAR_DECL => {
                    let initialized = initializers.len();
                    let explicit_static = decl
                        .children_with_tokens()
                        .any(|part| part.kind() == KW_static);
                    let views = self.declaration_views(ctx, &decl);
                    for (name, view) in views {
                        let written = decl
                            .child_nodes(DECL_ITEM)
                            .find(|declared| declared.child_text(NAME) == Some(name.as_str()))
                            .map(|declared| (declared.clone(), ast::exprs(&declared).next()));
                        let previous = self.design().lookup(ctx.scope, &name);
                        let object = match previous {
                            Some(object) => {
                                let existing = self.design().object(object);
                                let (port, first) = (existing.port, existing.loc);
                                let completion = incomplete.remove(&object);
                                if !(completion.is_some() || returns == Some(object))
                                    || !declared_variables.insert(object)
                                {
                                    // The program's error and not the
                                    // call's, so it does not wait.
                                    let before = self.held_diagnostics();
                                    let (later, first) = later_of(view.loc, first);
                                    self.duplicate_object(&name, later, first);
                                    startup.extend(self.take_diagnostics_from(before));
                                    continue;
                                }
                                if port == Some(Direction::Ref) {
                                    if let Some((_, Some(value))) = &written {
                                        let before = self.held_diagnostics();
                                        self.unsupported(
                                            Section::TasksFunctions,
                                            self.loc(value),
                                            "an initializer of the variable declaration of a \
                                             `ref` argument",
                                        );
                                        startup.extend(self.take_diagnostics_from(before));
                                    }
                                    continue;
                                }
                                if let Some(direction) = completion {
                                    let before = self.held_diagnostics();
                                    self.complete_argument(object, &direction, &view);
                                    startup.extend(self.take_diagnostics_from(before));
                                }
                                Some(object)
                            }
                            None => {
                                let object = self.declare(Object {
                                    name,
                                    scope: ctx.scope,
                                    kind: ObjKind::Var,
                                    ty: view.ty,
                                    port: None,
                                    implicit: false,
                                    net: None,
                                    loc: view.loc,
                                });
                                declared_variables.extend(object);
                                object
                            }
                        };
                        if node.language().is_systemverilog() {
                            if let (Some(object), Some((declaration, Some(value)))) =
                                (object, written)
                            {
                                initializers.push(VariableInitializer {
                                    object,
                                    declaration,
                                    value,
                                });
                            }
                        }
                    }
                    let diagnostics = self.take_diagnostics_from(held);
                    if explicit_static && initializers.len() > initialized {
                        startup.extend(diagnostics);
                    } else {
                        declarations.extend(diagnostics);
                    }
                }
                EVENT_DECL => self.declare_event(ctx, None, &decl),
                PARAM_DECL => {
                    self.declare_block_parameters(ctx, &decl);
                    declarations.extend(self.take_diagnostics_from(held));
                }
                TYPEDEF_DECL => self.unsupported(
                    Section::AggregateTypes,
                    loc,
                    "a typedef in a task or a function",
                ),
                IMPORT_DECL => {
                    self.unsupported(Section::Packages, loc, "an import in a task or a function")
                }
                LET_DECL => self.unsupported(
                    Section::SvExpressions,
                    loc,
                    "a `let` in a task or a function",
                ),
                TF_PORT => {}
                _ => self.unsupported(
                    Section::LocalDeclarations,
                    loc,
                    "a declaration inside a task or a function",
                ),
            }
        }
        if !automatic && !initializers.is_empty() {
            startup.append(&mut declarations);
        } else if let Some(deferred) = &mut self.deferring {
            deferred.append(&mut declarations);
        }
        (initializers, startup)
    }

    /// Complete the existing argument with the variable type resolved at
    /// its declaration, after any preceding local parameters. The two
    /// declarations must agree on ranges and signing supplied by both.
    fn complete_argument(&mut self, object: ObjectId, direction: &View, data: &View) {
        let port = self.design().object(object);
        let port_ty = self.design().r#type(direction.ty);
        let data_ty = self.design().r#type(data.ty);
        if port_ty.is_error() {
            return;
        }
        if !data_ty.is_error()
            && ((direction.ranged && port_ty.packed != data_ty.packed)
                || (!port_ty.unpacked.is_empty() && port_ty.unpacked != data_ty.unpacked)
                || (direction.signing.is_some()
                    && data.signing.is_some()
                    && direction.signing != data.signing))
        {
            self.error(
                Code::Port,
                data.loc,
                format!(
                    "the argument `{}` is declared as `{port_ty}` and as `{data_ty}`",
                    port.name
                ),
            );
            return;
        }
        let ty = if let Some(signed) = direction.signing.filter(|_| data.signing.is_none()) {
            let mut ty = data_ty.clone();
            ty.signed = signed;
            self.builder.add_type(ty)
        } else {
            data.ty
        };
        self.builder.set_object_type(object, ty);
    }

    /// How many diagnostics the declaration being read holds back.
    fn held_diagnostics(&self) -> usize {
        self.deferring.as_ref().map_or(0, Vec::len)
    }

    /// Takes back the diagnostics held since there were `held` of them.
    fn take_diagnostics_from(&mut self, held: usize) -> Vec<Diagnostic> {
        self.deferring
            .as_mut()
            .map_or_else(Vec::new, |deferred| deferred.split_off(held))
    }

    /// Lowers the body of each task and function a call the design lowers
    /// reaches, starting from processes and static initializers and
    /// following calls in automatic initializers and bodies: its statement,
    /// or a block without a name holding its statements (IEEE 1364-2005
    /// §10.3.3, §10.2.2; IEEE 1800 §13.4.1,
    /// §13.5.1), in the scope of the subroutine. A `return` in it finds
    /// the subroutine, and one in a fork-join block of it is refused. The
    /// block labels of the body are names of its scope, so a `disable` in
    /// the body finds them. What the declaration did not read is reported
    /// with the body. Static initializer diagnostics are reported when
    /// those initializers are lowered. Returns how many bodies were lowered.
    pub(crate) fn lower_subroutine_bodies(&mut self, ctx: Ctx, declared: Vec<Declared>) -> usize {
        let mut pending = declared;
        let mut lowered = Vec::new();
        while let Some(position) = pending
            .iter()
            .position(|declared| self.called.contains(&declared.id))
        {
            let declared = pending.remove(position);
            lowered.push(declared.id);
            self.lower_subroutine_body(ctx, declared);
        }
        for id in &lowered {
            for diagnostic in std::mem::take(self.deferred.entry(*id).or_default()) {
                self.report(diagnostic);
            }
        }
        for declared in &pending {
            self.deferred.remove(&declared.id);
        }
        lowered.len()
    }

    /// The body of one subroutine, in its scope.
    fn lower_subroutine_body(&mut self, ctx: Ctx, declared: Declared) {
        let Declared {
            id,
            own,
            initializer_calls,
        } = declared;
        self.called.extend(initializer_calls);
        let Some(node) = self.subroutine_node(id) else {
            return;
        };
        let inner = Ctx {
            scope: own,
            in_process: true,
            ..ctx
        };
        self.jumps.push(JumpScope::Subroutine);
        self.bodies.push(id);
        self.declare_block_names(own, &node);
        let statements: Vec<ast::Stmt> = node.children().filter_map(ast::Stmt::cast).collect();
        let loc = self.loc(&node);
        let body = match statements.as_slice() {
            [] => self.builder.add_stmt(Stmt {
                kind: StmtKind::Null,
                loc,
            }),
            [statement] => self.lower_stmt(inner, statement.syntax()),
            statements => {
                let stmts = statements
                    .iter()
                    .map(|statement| self.lower_stmt(inner, statement.syntax()))
                    .collect::<Box<[_]>>();
                self.builder.add_stmt(Stmt {
                    kind: StmtKind::Block { name: None, stmts },
                    loc,
                })
            }
        };
        self.bodies.pop();
        self.jumps.pop();
        self.subroutine_nodes.remove(&id);
        let mut record = self.design().subroutine(id).clone();
        record.body = Some(body);
        self.builder.set_subroutine(id, record);
    }

    /// The syntax node a declared subroutine was read from.
    fn subroutine_node(&self, id: SubroutineId) -> Option<SyntaxNode> {
        self.subroutine_nodes.get(&id).cloned()
    }

    // ---- calls ----------------------------------------------------------

    /// The subroutine a call names. The nearest declaration of the name
    /// supplies it, through the scopes around the call and through the
    /// scope of a subroutine the call stands in: the variable a function
    /// returns its result through hides its own name in its body, and a
    /// call of it there still names the function. A name that declares
    /// something else, or nothing, is an error at the name.
    fn callee(&mut self, ctx: Ctx, name: &str, loc: Loc) -> Option<SubroutineId> {
        let key = identifier_key(name);
        let mut scope = Some(ctx.scope);
        while let Some(id) = scope {
            if let Some(NonValueName::Subroutine(subroutine)) = self
                .non_value_names
                .get(&id)
                .and_then(|names| names.get(key))
            {
                return Some(*subroutine);
            }
            if let Some(object) = self.design().lookup(id, name) {
                let returns = self.design().subroutines().iter().any(|subroutine| {
                    subroutine.own == id
                        && matches!(
                            subroutine.kind,
                            SubroutineKind::Function { returns: Some(returns) } if returns == object
                        )
                });
                if !returns {
                    let object = self.design().object(object);
                    let message = match &object.kind {
                        ObjKind::Net(_) => format!("`{name}` names a net and cannot be called"),
                        ObjKind::Var => format!("`{name}` names a variable and cannot be called"),
                        ObjKind::Param { local, .. } => format!(
                            "`{name}` names a {} and cannot be called",
                            if *local { "localparam" } else { "parameter" }
                        ),
                        ObjKind::Specparam { .. } => {
                            format!("`{name}` names a specparam and cannot be called")
                        }
                        ObjKind::Event => format!("`{name}` names an event and cannot be called"),
                    };
                    self.error(Code::Undeclared, loc, message);
                    return None;
                }
            } else if let Some(kind) = self
                .non_value_names
                .get(&id)
                .and_then(|names| names.get(key))
            {
                let message = match kind {
                    NonValueName::Block(_) => {
                        format!("`{name}` names a block and cannot be called")
                    }
                    NonValueName::GenerateBlock => {
                        format!("`{name}` names a generate block and cannot be called")
                    }
                    NonValueName::Instance => {
                        format!("`{name}` names an instance and cannot be called")
                    }
                    NonValueName::Genvar => {
                        format!("`{name}` names a genvar outside its generate loop and cannot be called")
                    }
                    NonValueName::Subroutine(_) => unreachable!(),
                };
                self.error(Code::Undeclared, loc, message);
                return None;
            }
            scope = self.design().scope(id).parent;
        }
        self.error(Code::Undeclared, loc, format!("nothing declares `{name}`"));
        None
    }

    /// A call of the task or the function `name` (IEEE 1364-2005 §10.2.2,
    /// §10.3.3; IEEE 1800 §13.5.2): the call is held with its arguments
    /// in the order the subroutine declares them, a named argument bound
    /// to the argument of its name. A call gives each argument once; an
    /// actual of an output, an inout or a `ref` argument shall be an
    /// lvalue, a `ref` a variable. An argument a call leaves out (IEEE
    /// 1800 §13.5.4), by position, with an empty one, `,`, an empty named
    /// one, `.b()`, or a comma that ends the list, `(a,)`, takes the
    /// default of its declaration, and is an error at the call when it
    /// has none. A task or a function declared `void` cannot be called in
    /// an expression. Read as Verilog-2005, a function cannot be called as
    /// a statement.
    pub(crate) fn user_call(
        &mut self,
        ctx: Ctx,
        name: &str,
        list: Option<ast::ArgList>,
        loc: Loc,
        statement: bool,
        verilog_2005: bool,
    ) -> ExprId {
        let Some(id) = self.callee(ctx, name, loc) else {
            return self.unread_expr(loc);
        };
        self.called.insert(id);
        let mut actuals = Vec::new();
        if let Some(list) = &list {
            for arg in list.args() {
                let at = self.loc(arg.syntax());
                let named = arg.name().map(str::to_owned);
                // A named argument written `.b()` gives no expression: the
                // call leaves the argument out, as `,` does.
                let empty_named = named.is_some()
                    && matches!(
                        arg.expr(),
                        Some(ast::Expr::Node(ast::ExprKind::Paren(ref paren)))
                            if paren.inner().is_none()
                    );
                if arg.is_empty() || empty_named {
                    actuals.push(Actual {
                        name: named,
                        expr: None,
                        loc: at,
                    });
                    continue;
                }
                let expr = match arg.expr() {
                    Some(written) => Some(self.written(ctx, &written)),
                    None => {
                        self.unsupported(Section::SvExpressions, at, "an argument");
                        Some(self.unread_expr(at))
                    }
                };
                actuals.push(Actual {
                    name: named,
                    expr,
                    loc: at,
                });
            }
            // A comma that ends the list is an argument left out, as the
            // optional item of the list of arguments makes it; both
            // references read it so.
            if list.has_trailing_comma() {
                let comma = list
                    .syntax()
                    .children_with_tokens()
                    .filter(|element| !element.is_trivia())
                    .take_while(|element| element.kind() != RPAREN)
                    .last()
                    .and_then(|element| element.into_token())
                    .map_or(loc, |token| self.token_loc(&token));
                actuals.push(Actual {
                    name: None,
                    expr: None,
                    loc: comma,
                });
            }
        }
        let subroutine = self.design().subroutine(id);
        let (what, task, void) = match subroutine.kind {
            SubroutineKind::Task => ("task", true, false),
            SubroutineKind::Function { returns: None } => ("function declared `void`", false, true),
            SubroutineKind::Function { .. } => ("function", false, false),
        };
        let called = subroutine.name.clone();
        let statement_function = statement && !task;
        if !statement && (task || void) {
            self.error(
                Code::Call,
                loc,
                format!("`{called}` is a {what} and cannot be called in an expression"),
            );
        }
        if statement_function && verilog_2005 {
            self.error(
                Code::Syntax,
                loc,
                "a function called as a statement requires SystemVerilog (IEEE 1364-2005 \
                 A.6.3; IEEE 1800 A.6.9)"
                    .to_owned(),
            );
        }
        let args = self.bind_arguments(id, &actuals, loc).unwrap_or_else(|| {
            actuals
                .iter()
                .filter_map(|actual| actual.expr)
                .collect::<Vec<_>>()
        });
        self.builder.add_expr(Expr {
            kind: ExprKind::Call {
                callee: Callee::Function(id),
                args: args.into_boxed_slice(),
            },
            loc,
        })
    }

    /// The actuals of a call in the order of the formal arguments, or
    /// `None` when the call does not fit the subroutine and was reported.
    fn bind_arguments(
        &mut self,
        id: SubroutineId,
        actuals: &[Actual],
        loc: Loc,
    ) -> Option<Vec<ExprId>> {
        let subroutine = self.design().subroutine(id);
        let (name, task) = (
            subroutine.name.clone(),
            subroutine.kind == SubroutineKind::Task,
        );
        let the = if task { "task" } else { "function" };
        let count = subroutine.arguments.len();
        let mut bound: Vec<Option<&Actual>> = vec![None; count];
        let mut valid = true;
        let mut named = false;
        for (position, actual) in actuals.iter().enumerate() {
            let index = match &actual.name {
                Some(argument) => {
                    named = true;
                    let index = self
                        .design()
                        .subroutine(id)
                        .arguments
                        .iter()
                        .position(|formal| {
                            identifier_key(&formal.name) == identifier_key(argument)
                        });
                    let Some(index) = index else {
                        valid = false;
                        self.error(
                            Code::Call,
                            actual.loc,
                            format!("the {the} `{name}` has no argument `{argument}`"),
                        );
                        continue;
                    };
                    if bound[index].is_some() {
                        valid = false;
                        self.error(
                            Code::Call,
                            actual.loc,
                            format!(
                                "the argument `{argument}` of the {the} `{name}` is given twice"
                            ),
                        );
                        continue;
                    }
                    index
                }
                None if named => {
                    valid = false;
                    self.error(
                        Code::Call,
                        actual.loc,
                        format!(
                            "an argument with no name follows a named one in the call of the \
                             {the} `{name}`"
                        ),
                    );
                    continue;
                }
                None if position >= count => continue,
                None => position,
            };
            bound[index] = Some(actual);
        }
        let positional = actuals
            .iter()
            .filter(|actual| actual.name.is_none())
            .count();
        if positional > count {
            valid = false;
            self.error(
                Code::Call,
                loc,
                format!(
                    "the {the} `{name}` takes {}, and the call gives {positional}",
                    argument_count(count)
                ),
            );
        }
        let formals: Vec<(String, Direction, Option<ExprId>)> = self
            .design()
            .subroutine(id)
            .arguments
            .iter()
            .map(|formal| (formal.name.clone(), formal.direction, formal.default))
            .collect();
        let mut ordered = Vec::with_capacity(count);
        for ((formal, direction, default), actual) in formals.into_iter().zip(bound) {
            // An argument the call leaves out takes the default of its
            // declaration (IEEE 1800 §13.5.4), and is missing without one.
            let supplied = actual.and_then(|actual| actual.expr);
            let Some(expr) = supplied.or(default) else {
                valid = false;
                self.error(
                    Code::Call,
                    loc,
                    format!(
                        "the argument `{formal}` of the {the} `{name}` is not given by the call"
                    ),
                );
                continue;
            };
            if let Some(at) = supplied.map(|expr| self.design().expr(expr).loc) {
                let takes = match direction {
                    Direction::Output => "an output argument",
                    Direction::Inout => "an inout argument",
                    Direction::Ref => "a `ref` argument",
                    Direction::Input => "",
                };
                match direction {
                    Direction::Output | Direction::Inout if !self.is_lvalue(expr) => {
                        valid = false;
                        self.error(
                            Code::Call,
                            at,
                            format!(
                                "the actual of {takes} `{formal}` of the {the} `{name}` shall be an \
                                 lvalue (IEEE 1364-2005 §10.2.2; IEEE 1800 §13.5.2)"
                            ),
                        );
                    }
                    Direction::Ref
                        if !matches!(self.design().expr(expr).kind, ExprKind::Ref(_)) =>
                    {
                        valid = false;
                        self.error(
                            Code::Call,
                            at,
                            format!(
                                "the actual of {takes} `{formal}` of the {the} `{name}` shall be a \
                                 variable (IEEE 1800 §13.5.2)"
                            ),
                        );
                    }
                    _ => {}
                }
            }
            ordered.push(expr);
        }
        valid.then_some(ordered)
    }

    /// A `return` statement (IEEE 1800 §13.4.1, §13.5.1): it ends the
    /// call of the task or the function it stands in. A function returns
    /// the value written, a task and a function declared `void` return
    /// none. It stands in the body of a subroutine and not in a fork-join
    /// block of the body; elsewhere each is an error at the keyword.
    pub(crate) fn return_stmt(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let loc = self.loc(node);
        let in_body = self.jumps.contains(&JumpScope::Subroutine);
        // A loop between the `fork` and the `return` does not hide the fork.
        let enclosing = self
            .jumps
            .iter()
            .rev()
            .find(|scope| matches!(scope, JumpScope::Fork | JumpScope::Subroutine));
        match enclosing {
            Some(JumpScope::Fork) if in_body => self.error(
                Code::Jump,
                loc,
                "`return` cannot be used inside a fork-join block of the body of a task or a \
                 function (IEEE 1800 §9.2.3)"
                    .to_owned(),
            ),
            _ if !in_body => self.error(
                Code::Jump,
                loc,
                "`return` can only be used in the body of a task or a function (IEEE 1800 \
                 §13.4.1, §13.5.1)"
                    .to_owned(),
            ),
            _ => {}
        }
        let statement = ast::ReturnStmt::from_syntax(node.clone());
        let value = statement.value().map(|value| self.lower_expr(ctx, &value));
        if in_body {
            let id = self.bodies.last().copied();
            let kind = id.map(|id| self.design().subroutine(id).kind);
            match (value, kind) {
                (Some(_), Some(SubroutineKind::Task)) => self.error(
                    Code::Jump,
                    loc,
                    "a task returns no value: `return;` stands alone in a task (IEEE 1800 \
                     §13.5.1)"
                        .to_owned(),
                ),
                (Some(_), Some(SubroutineKind::Function { returns: None })) => self.error(
                    Code::Jump,
                    loc,
                    "a function declared `void` returns no value (IEEE 1800 §13.4)".to_owned(),
                ),
                (None, Some(SubroutineKind::Function { returns: Some(_) })) => self.error(
                    Code::Jump,
                    loc,
                    "a function returns a value: `return expression;` (IEEE 1800 §13.4.1)"
                        .to_owned(),
                ),
                _ => {}
            }
        }
        StmtKind::Return(value)
    }
}

/// How many arguments a subroutine takes, in words.
fn argument_count(count: usize) -> String {
    match count {
        0 => "no arguments".to_owned(),
        1 => "1 argument".to_owned(),
        count => format!("{count} arguments"),
    }
}
