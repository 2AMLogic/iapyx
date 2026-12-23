//! Tasks and functions (IEEE 1364-2005 clause 10; IEEE 1800 clause 13):
//! what a declaration elaborates to, how a call binds its arguments to the
//! subroutine it names, and `return`.

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode};

use super::decl::{inherits_port_type, ConstantSite, View};
use super::expr::binary_op;
use super::{direction_of, plan, Ctx, Elaborator, NonValueName};
use crate::body_rules::{self, Body, Rule};
use crate::design::{
    Argument, BinaryOp, Callee, Code, Direction, Expr, ExprId, ExprKind, Initializer, Loc, ObjKind,
    Object, ObjectId, Scope, ScopeId, Section, Select, Stmt, StmtKind, Subroutine, SubroutineId,
    SubroutineKind, Type, TypeId,
};
use crate::elab::Diagnostic;
use crate::typing::scope::identifier_key;
use crate::typing::system::is_size_query;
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
    ty: TypeId,
    loc: Loc,
    /// The default value the header writes for an input (IEEE 1800
    /// §13.5.4), read as IEEE 1800.
    default: Option<SyntaxNode>,
}

/// The arguments of a subroutine declared so far, in order.
#[derive(Default)]
struct Formals {
    arguments: Vec<Argument>,
    /// The default values the header writes, each with the position of its
    /// argument. They are lowered once the body's variables are declared.
    defaults: Vec<(usize, SyntaxNode)>,
    /// The arguments a variable declaration of the body can complete, each
    /// as its direction declaration writes it.
    incomplete: HashMap<ObjectId, View>,
    /// The arguments of the body whose direction declarations are not read
    /// yet: each has its name and no type.
    unread: HashSet<ObjectId>,
    /// The arguments a port type needed and could not have, each reported at
    /// the port.
    refused: HashSet<ObjectId>,
    /// A variable declared before its direction is already visible under its own type.
    preceding: HashMap<ObjectId, View>,
    /// The parameter declarations of the body read so far, each with the
    /// diagnostics its reading gave when the type of an argument needed it
    /// ahead of its place. The body reports those there, and does not read
    /// the declaration again.
    parameters: Vec<(SyntaxNode, Vec<Diagnostic>)>,
}

impl Formals {
    /// Whether `parameter`, a parameter declaration of the body, has been
    /// read, in its place or ahead of it.
    fn has_read(&self, parameter: &SyntaxNode) -> bool {
        self.parameters
            .iter()
            .any(|(declared, _)| declared == parameter)
    }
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

/// The names the paths of a node are written with.
fn path_names(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    node.descendants().filter(|part| part.kind() == PATH_NAME)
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

    /// A port declared in the body of a task or a function whose header
    /// lists its ports is a syntax error at the declaration, in both
    /// languages and when the list is empty: the production with a list in
    /// parentheses is followed by block item declarations alone, and the
    /// one a port declaration belongs to has no parentheses (IEEE 1800-2017
    /// A.2.6, A.2.7). Icarus Verilog refuses it where Verilator adds the
    /// port to the list. The grammar refuses it before anything is
    /// elaborated, so the check reads each declaration a file writes, once:
    /// in a generate branch the design does not take and in a definition no
    /// instance reaches too, whether or not a call reaches the subroutine.
    /// The arguments are the ones the header lists. A method of a class is
    /// declared by the same productions, and a constructor by its own,
    /// which takes no port declaration either (A.1.9).
    pub(super) fn refuse_body_ports_beside_a_list(&mut self, node: &SyntaxNode) {
        if node.child_node(ARG_LIST).is_none() {
            return;
        }
        let constructor = node
            .child_node(NAME)
            .and_then(|name| name.descendant_tokens().last())
            .is_some_and(|token| token.kind() == KW_new);
        let (what, clause) = match node.kind() {
            TASK_DECL => ("task", "A.2.7"),
            _ if constructor => ("function", "A.1.9"),
            _ => ("function", "A.2.6"),
        };
        // One declaration can name several ports, `input a, b;`.
        for port in node
            .child_nodes(BLOCK_ITEM)
            .filter_map(|item| item.child_node(TF_PORT))
        {
            let at = self.loc(&port);
            self.error(
                Code::Syntax,
                at,
                format!(
                    "a {what} whose header lists its ports in parentheses declares no port in \
                     its body (IEEE 1800-2017 {clause})"
                ),
            );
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
        let mut formals = Formals::default();
        self.body_in_order = Some(own);
        match &header.ports {
            Some(list) => self.header_arguments(inner, list, &mut formals),
            None => self.reserve_body_arguments(inner, node, &mut formals),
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
            self.body_variables(inner, node, automatic, &mut formals, returns);
        self.body_in_order = None;
        // Startup initializers can also name header arguments and the return
        // variable. Include the diagnostics held before reading body items.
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
        // of the body as a statement of the body does. A name an argument
        // declared before the default and the scope that declares the
        // subroutine both know is the argument, the local item (IEEE
        // 1800-2017 §23.9); the names the subroutine does not declare are
        // read where it is declared (§13.5.3). The constant evaluator reads
        // a default by the same rule (`SignatureScope` in
        // `typing/const_fn.rs`). A call that leaves the argument out
        // passes it.
        let mut arguments = formals.arguments;
        for (index, default) in formals.defaults {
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
            initializer: Some(id),
            ..ctx
        };
        let previous_calls = if record.automatic {
            self.deferring = Some(Vec::new());
            Some(std::mem::take(&mut self.called))
        } else {
            None
        };
        record.initializers = initializers
            .into_iter()
            .map(|initializer| {
                let reports = self.report_attempts;
                let value = self.lower_expr(inner, &initializer.value);
                let quiet = reports == self.report_attempts;
                self.check_initializer_type(
                    inner,
                    initializer.object,
                    &initializer.value,
                    value,
                    quiet,
                );
                self.initializer_slices.clear();
                Initializer {
                    object: initializer.object,
                    value,
                    loc: self.initializer_loc(&initializer.declaration, &initializer.value),
                }
            })
            .collect();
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
        let queried =
            self.initializer_query(ctx, &[value], node, |evaluator| evaluator.type_of(node));
        let queried = match queried {
            Ok(ty) => Some(ty),
            Err(found) => {
                if quiet {
                    for diagnostic in found {
                        if diagnostic.code != Code::Unsupported {
                            self.error(
                                Code::Assignment,
                                diagnostic.loc.unwrap_or(loc),
                                diagnostic.message,
                            );
                        }
                    }
                }
                None
            }
        };
        // A resolved object or function has a declared type even if typing
        // an operand encountered an unsupported construct.
        let Some(source) = self.initializer_stored_type(value).or(queried) else {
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

    /// Query an initializer or one of its bounds in its lexical scope. Calls
    /// and reads of a function's return variable have separate lookups (§13.4).
    /// A function `lowered` calls takes its actuals in the types its
    /// declaration elaborated to.
    fn initializer_query<T>(
        &self,
        ctx: Ctx,
        lowered: &[ExprId],
        node: &SyntaxNode,
        read: impl FnOnce(&mut crate::typing::Evaluator<'_>) -> T,
    ) -> Result<T, Vec<Diagnostic>> {
        let loc = self.loc(node);
        let site = plan::Site {
            reference: Some(loc),
            in_specparam: true,
            declaration: &|name| self.procedural_declaration(ctx, name, loc),
        };
        let mut formals = Vec::new();
        for expr in lowered {
            self.called_formals(*expr, &mut formals);
        }
        plan::query_expression_resolved(
            self.hierarchy,
            ctx.plan_scope,
            site,
            plan::Lowered {
                fixed_slices: &self.initializer_slices,
                formals: &formals,
            },
            read,
        )
    }

    /// The types of the arguments of each function the expression calls, as
    /// its declaration elaborated them: a body declaration that completes
    /// one reads the parameters of the body (IEEE 1800 §13.3, §13.4).
    fn called_formals(&self, expr: ExprId, formals: &mut Vec<plan::Formals>) {
        let design = self.design();
        for expr in design.walk_expr(expr) {
            let ExprKind::Call {
                callee: Callee::Function(id),
                ..
            } = expr.kind
            else {
                continue;
            };
            let Some(node) = self.subroutine_nodes.get(&id) else {
                continue;
            };
            if formals.iter().any(|(known, _)| known == node) {
                continue;
            }
            let types = design
                .subroutine(id)
                .arguments
                .iter()
                .map(|argument| {
                    let ty = design.object(argument.object).ty;
                    (
                        identifier_key(&argument.name).to_owned(),
                        plan::data_type(design.r#type(ty)),
                    )
                })
                .collect();
            formals.push((node.clone(), types));
        }
    }

    /// A slice of an unpacked array of fixed size has constant bounds in
    /// the direction of the array, or a constant positive width (IEEE 1800
    /// §7.4.6). Check the operands before supplying the resulting array
    /// type to the enclosing expression.
    pub(super) fn check_initializer_slice(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        base: ExprId,
        bounds: &[(SyntaxNode, ExprId)],
        select: &Select,
    ) {
        let Some(DataType::Array(mut array)) = self.initializer_stored_type(base) else {
            return;
        };
        let Some(ArrayDimension::Fixed(declared)) = array.dims.first() else {
            return;
        };
        let declared = *declared;
        let loc = self.loc(node);
        let indexed = matches!(select, Select::Up { .. } | Select::Down { .. });
        let mut fixed_base = None;
        let mut constants = Vec::new();
        for (position, (bound, operand)) in bounds.iter().enumerate() {
            if matches!(self.design().expr(*operand).kind, ExprKind::Unsupported) {
                return;
            }
            let queried = self.initializer_query(ctx, &[*operand], bound, |evaluator| {
                evaluator.type_of(bound)
            });
            let at = self.loc(bound);
            match queried {
                Err(found) => {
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
                // The base of an indexed part select may vary at run time,
                // and is an integer as an index is (IEEE 1800 §11.5.1).
                Ok(ty) if indexed && position == 0 => {
                    if ty != DataType::Error && !ty.is_integral() {
                        self.error(Code::Range, at, format!("`{ty}` is not an integer"));
                        return;
                    }
                }
                Ok(_) => {}
            }
            // A fixed-size type query needs only its operand's declared
            // type. Value reads elsewhere in the bound must still be constant.
            let value = self
                .initializer_query(ctx, &[*operand], bound, |evaluator| {
                    let value = evaluator.evaluate(bound, None)?.to_i128()?;
                    evaluator.check_constant_expression(bound).then_some(value)
                })
                .ok()
                .flatten();
            if indexed && position == 0 {
                fixed_base = value;
                continue;
            }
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
            return;
        }
        // A query of a constant slice reads its selected indices (§20.7).
        // With a runtime base, only the number of elements is known here.
        let range = match constants.as_slice() {
            [width] => match fixed_base {
                Some(base) => {
                    declared.indexed_slice(base, width - 1, matches!(select, Select::Up { .. }))
                }
                None => Range::new(0, width - 1),
            },
            [left, right] => {
                if i128::try_from(left.abs_diff(*right)).is_err() {
                    self.error(Code::Range, loc, "the slice is too wide".to_owned());
                    return;
                }
                Range::new(*left, *right)
            }
            _ => return,
        };
        array.dims[0] = ArrayDimension::Fixed(range);
        self.initializer_slices
            .push((node.clone(), DataType::Array(array)));
    }

    /// The declared type of an object or function result, or the type of
    /// an element or validated slice of a fixed array (§7.4.5, §7.4.6).
    /// An initializer of a subroutine variable reads a slice as
    /// `check_initializer_slice` validated it, where `stored_type` computes
    /// one from the lowered bounds for a statement.
    fn initializer_stored_type(&self, expr: ExprId) -> Option<DataType> {
        match &self.design().expr(expr).kind {
            ExprKind::Ref(id) => Some(plan::data_type(
                self.design().r#type(self.design().object(*id).ty),
            )),
            ExprKind::Call {
                callee: Callee::Function(id),
                ..
            } => {
                let SubroutineKind::Function {
                    returns: Some(result),
                } = self.design().subroutine(*id).kind
                else {
                    return None;
                };
                Some(plan::data_type(
                    self.design().r#type(self.design().object(result).ty),
                ))
            }
            ExprKind::Select {
                base,
                select: Select::Bit(_),
            } => Some(self.initializer_stored_type(*base)?.array()?.element_type()),
            ExprKind::Select { .. } => {
                let end = self.design().expr(expr).loc.end;
                self.initializer_slices
                    .iter()
                    .rev()
                    .find(|(select, _)| select.text_range().end.as_u32() == end)
                    .map(|(_, ty)| ty.clone())
            }
            _ => None,
        }
    }

    /// Declares one argument in the scope of the subroutine, before the next
    /// one is read: the type of a later argument can name it, as `input
    /// logic [$bits(a)-1:0] b` after `input int a` does (IEEE 1800 §13.3,
    /// §13.4).
    fn declare_formal(&mut self, ctx: Ctx, formal: Formal, formals: &mut Formals) {
        let Formal {
            name,
            direction,
            ty,
            loc,
            default,
        } = formal;
        let object = self.declare(Object {
            name: name.clone(),
            scope: ctx.scope,
            kind: ObjKind::Var,
            ty,
            port: Some(direction),
            implicit: false,
            net: None,
            loc,
        });
        let Some(object) = object else {
            return;
        };
        if let Some(default) = default {
            formals.defaults.push((formals.arguments.len(), default));
        }
        formals.arguments.push(Argument {
            name,
            direction,
            object,
            default: None,
            loc,
        });
    }

    /// The arguments an ANSI-style header lists (IEEE 1364-2001 §10.2.1,
    /// §10.3.1; IEEE 1800 §13.3): each with the direction it writes, or
    /// that of the argument before it, and `input` for the first. A bare
    /// name inherits the whole declaration before it. The default value of
    /// an input is read (IEEE 1800 §13.5.4); one on an `output`, an
    /// `inout` or a `ref` argument is reported where it stands. Read as
    /// Verilog-2005, a default is refused with the declaration.
    fn header_arguments(&mut self, ctx: Ctx, list: &ast::ArgList, formals: &mut Formals) {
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
            let formal = Formal {
                name,
                direction,
                ty: view.ty,
                loc,
                default,
            };
            self.declare_formal(ctx, formal, formals);
        }
    }

    /// Reserve the argument objects before reading the body. A variable
    /// declared above its direction then completes the same object, and a
    /// conflicting declaration cannot remove an argument from the signature.
    /// Each port receives its type in source order alongside the block items.
    fn reserve_body_arguments(&mut self, ctx: Ctx, node: &SyntaxNode, formals: &mut Formals) {
        let mut unresolved = None;
        for item in node.child_nodes(BLOCK_ITEM) {
            let mut direction = Direction::Input;
            for port in item.child_nodes(TF_PORT).map(ast::TfPort::from_syntax) {
                let Some(name) = port.name() else { continue };
                direction = port.direction().and_then(direction_of).unwrap_or(direction);
                let decl = port.syntax().child_node(DECL_ITEM);
                let loc = self.name_loc(decl.as_ref().unwrap_or(port.syntax()));
                let ty = *unresolved.get_or_insert_with(|| self.builder.add_type(Type::ERROR));
                self.declare_formal(
                    ctx,
                    Formal {
                        name: name.to_owned(),
                        direction,
                        ty,
                        loc,
                        default: None,
                    },
                    formals,
                );
            }
        }
        formals.unread = formals.arguments.iter().map(|a| a.object).collect();
    }

    /// Read the ports of one direction declaration at their place in the body.
    fn body_port_types(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        item: &SyntaxNode,
        formals: &mut Formals,
        startup: &mut Vec<Diagnostic>,
    ) {
        let mut previous: Option<(View, bool)> = None;
        for port in item.child_nodes(TF_PORT).map(ast::TfPort::from_syntax) {
            let inherits = inherits_port_type(port.syntax())
                || (!port.syntax().language().is_systemverilog()
                    && port
                        .syntax()
                        .children_with_tokens()
                        .all(|part| part.is_trivia() || part.kind() == NAME));
            let (base, can_complete) = if inherits { previous.clone() } else { None }
                .unwrap_or_else(|| {
                    let scan = self.scan(port.syntax());
                    let written: Vec<_> = port
                        .syntax()
                        .children()
                        .filter(|part| part.kind() != DECL_ITEM)
                        .collect();
                    let base = self.read_among_arguments(ctx, node, &written, formals, |this| {
                        this.view(ctx, port.syntax(), &scan, None)
                    });
                    let implicit = !base.typed
                        && !base.reg
                        && !port
                            .syntax()
                            .children_with_tokens()
                            .any(|part| part.kind() == KW_var);
                    (base, implicit)
                });
            previous = Some((base.clone(), can_complete));
            let Some(name) = port.name() else { continue };
            let Some(object) = self.design().lookup(ctx.scope, name) else {
                continue;
            };
            let decl = port.syntax().child_node(DECL_ITEM);
            let loc = self.name_loc(decl.as_ref().unwrap_or(port.syntax()));
            if loc != self.design().object(object).loc && !formals.preceding.contains_key(&object) {
                continue; // A duplicate port name was reported when reserving it.
            }
            let decl = decl.as_ref().unwrap_or(port.syntax());
            let view =
                self.read_among_arguments(ctx, node, std::slice::from_ref(decl), formals, |this| {
                    this.with_unpacked(ctx, &base, decl)
                });
            let direction = View { loc, ..view };
            self.builder.set_object_type(object, direction.ty);
            formals.unread.remove(&object);
            if let Some(data) = formals.preceding.remove(&object) {
                let held = self.held_diagnostics();
                if can_complete {
                    self.complete_argument(object, &direction, &data);
                } else {
                    self.duplicate_object(name, loc, data.loc);
                }
                startup.extend(self.take_diagnostics_from(held));
            } else if can_complete {
                formals.incomplete.insert(object, direction);
            }
        }
    }

    /// Reads a type a port writes in `written` with `read`, once each
    /// argument it names has the type a variable declaration of the body
    /// completes it with: in `input a; input [$bits(a)-1:0] b; integer a;`
    /// the argument `a` is an integer, wherever its name is read. The port
    /// is reported when its type needs an argument that cannot be completed
    /// yet, and is read when it does not: `1 ? 8 : $bits(a)` is 8 whatever
    /// the type of `a` is.
    fn read_among_arguments(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        written: &[SyntaxNode],
        formals: &mut Formals,
        read: impl FnOnce(&mut Self) -> View,
    ) -> View {
        let needed = self.prepare_argument_types(ctx, node, written, formals);
        let view = read(self);
        match needed {
            Some((argument, at)) if !self.design().r#type(view.ty).is_error() => {
                formals.refused.insert(argument);
                self.unsupported(
                    Section::TasksFunctions,
                    at,
                    "a port type that names an argument whose later declaration reads a name of \
                     the body",
                );
                let ty = self.builder.add_type(Type::ERROR);
                View { ty, ..view }
            }
            _ => view,
        }
    }

    /// Complete arguments whose types this declaration reads, returning the
    /// first one that still depends on a later body declaration, and where
    /// the declaration names it.
    fn prepare_argument_types(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        written: &[SyntaxNode],
        formals: &mut Formals,
    ) -> Option<(ObjectId, Loc)> {
        let mut waiting = Vec::new();
        for name in written.iter().flat_map(path_names) {
            if let Some(argument) = self.named_argument(ctx, &name) {
                if !self.complete_ahead(ctx, node, argument, formals, &mut Vec::new()) {
                    waiting.push(argument);
                }
            }
        }
        written
            .iter()
            .find_map(|part| self.needed_argument(ctx, part, &waiting, false))
    }

    /// Complete the arguments whose types a variable or a parameter of the
    /// body reads, and report `what` where it needs one that cannot be
    /// completed yet. A port that needed the same argument has reported it.
    fn prepare_local_types(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        written: &[SyntaxNode],
        formals: &mut Formals,
        what: &str,
    ) {
        if let Some((argument, at)) = self.prepare_argument_types(ctx, node, written, formals) {
            if !formals.refused.contains(&argument) {
                self.unsupported(Section::TasksFunctions, at, what);
            }
        }
    }

    /// The object of the subroutine a name in the type of a port names.
    fn named_argument(&self, ctx: Ctx, name: &SyntaxNode) -> Option<ObjectId> {
        self.design().lookup(ctx.scope, name.first_token_text()?)
    }

    /// The argument of `waiting` whose type a port needs that `node`, a part
    /// of the type of the port, names first, and where. An operand the expression does
    /// not evaluate, `skipped`, still gives it a width and a sign, so an
    /// argument named there is needed too, except in `$bits` and the other
    /// queries of a size: each is an `int` whatever it reads (IEEE 1800
    /// §20.6.2, §20.7).
    fn needed_argument(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        waiting: &[ObjectId],
        skipped: bool,
    ) -> Option<(ObjectId, Loc)> {
        if waiting.is_empty() {
            return None;
        }
        if skipped && node.kind() == CALL {
            let callee = ast::Call::from_syntax(node.clone()).callee();
            let query = callee.filter(ast::PathExpr::is_system).is_some_and(|name| {
                name.name()
                    .and_then(|name| name.strip_prefix('$'))
                    .is_some_and(is_size_query)
            });
            if query {
                return None;
            }
        }
        if node.kind() == PATH_NAME {
            return self
                .named_argument(ctx, node)
                .filter(|argument| waiting.contains(argument))
                .map(|argument| (argument, self.loc(node)));
        }
        let unevaluated = self.unevaluated_operand(ctx, node, waiting);
        node.children().find_map(|part| {
            let skipped = skipped || unevaluated.as_ref() == Some(&part);
            self.needed_argument(ctx, &part, waiting, skipped)
        })
    }

    /// The operand of `?:`, `&&` or `||` that a constant condition or first
    /// operand leaves unevaluated (IEEE 1800 §11.3.5, §11.4.11). One that
    /// needs an argument of `waiting` itself decides nothing yet.
    fn unevaluated_operand(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        waiting: &[ObjectId],
    ) -> Option<SyntaxNode> {
        let (decides, if_true, if_false) = match node.kind() {
            CONDITIONAL_EXPR => {
                let conditional = ast::ConditionalExpr::from_syntax(node.clone());
                let (then, otherwise) = (conditional.then_expr(), conditional.else_expr());
                (conditional.condition()?, otherwise, then)
            }
            BINARY_EXPR => {
                let binary = ast::BinaryExpr::from_syntax(node.clone());
                let (first, second) = (binary.lhs()?, binary.rhs());
                match binary_op(binary.op_token()?.kind())? {
                    BinaryOp::LogicalAnd => (first, None, second),
                    BinaryOp::LogicalOr => (first, second, None),
                    _ => return None,
                }
            }
            _ => return None,
        };
        if self
            .needed_argument(ctx, &decides, waiting, false)
            .is_some()
        {
            return None;
        }
        let held = self.held_diagnostics();
        let value = self.declaration_constant(ctx, &decides, ConstantSite::Range);
        self.take_diagnostics_from(held);
        if value.truth()? {
            if_true
        } else {
            if_false
        }
    }

    /// Gives an argument the type of the variable declaration that completes
    /// it, when the body has one, and those the type names theirs before it:
    /// an argument a declaration of the body completes too, and the
    /// parameters the body declares above the declaration, which are
    /// declared here, each once. The declaration is read again in its turn,
    /// which reports what is wrong with it. It waits when its type, or one of
    /// those parameters, names an argument that waits itself or a name of
    /// the body that is not read yet (`unread_names`). The range the
    /// argument was declared with is final all the same, as the two
    /// declarations write the same one. With no such range the argument is
    /// left, and the result is `false`. `completing` holds the arguments
    /// being completed, so that a type that names itself waits.
    fn complete_ahead(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        argument: ObjectId,
        formals: &mut Formals,
        completing: &mut Vec<ObjectId>,
    ) -> bool {
        let Some(direction) = formals.incomplete.get(&argument).cloned() else {
            return true;
        };
        if completing.contains(&argument) {
            return false;
        }
        let is_named = |name: &SyntaxNode, key: &str| {
            name.first_token_text()
                .is_some_and(|text| identifier_key(text) == key)
        };
        let name = self.design().object(argument).name.clone();
        let declaration = node
            .child_nodes(BLOCK_ITEM)
            .filter_map(|item| item.child_node(VAR_DECL))
            .find_map(|decl| {
                let item = decl.child_nodes(DECL_ITEM).find(|item| {
                    item.child_node(NAME)
                        .is_some_and(|declared| is_named(&declared, identifier_key(&name)))
                })?;
                Some((decl, item))
            });
        let Some((decl, item)) = declaration else {
            return true;
        };
        // The initializer is no part of the type.
        let named: Vec<String> = decl
            .children()
            .filter(|part| part.kind() != DECL_ITEM)
            .chain(item.child_nodes(UNPACKED_DIMENSION))
            .flat_map(|part| path_names(&part).collect::<Vec<_>>())
            .filter_map(|name| name.first_token_text().map(str::to_owned))
            .collect();
        completing.push(argument);
        let waits = named
            .iter()
            .any(|name| match self.design().lookup(ctx.scope, name) {
                Some(declared) if !formals.unread.contains(&declared) => {
                    !self.complete_ahead(ctx, node, declared, formals, completing)
                }
                _ => !self.reads_ahead(ctx, node, name, &decl, formals, completing),
            });
        completing.pop();
        let held = self.held_diagnostics();
        let scan = self.scan(&decl);
        let data = if !waits {
            let base = self.view(ctx, &decl, &scan, None);
            Some(self.with_unpacked(ctx, &base, &item))
        } else if item.child_node(UNPACKED_DIMENSION).is_none() {
            self.with_range_of(&direction, &scan)
        } else {
            None
        };
        if let Some(data) = &data {
            self.complete_argument(argument, &direction, data);
        }
        self.take_diagnostics_from(held);
        data.is_some()
    }

    /// The names the body declares, other than by a parameter, which are not
    /// read yet: the port being read and those after it, and the variables,
    /// the events, the types and the members of enums declared below it.
    /// Read now, each would be taken for a declaration of the scope around.
    fn unread_names(&self, ctx: Ctx, node: &SyntaxNode, formals: &Formals) -> HashSet<String> {
        node.child_nodes(BLOCK_ITEM)
            .flat_map(|item| item.children().collect::<Vec<_>>())
            .filter(|decl| !matches!(decl.kind(), ATTRIBUTE | PARAM_DECL))
            .flat_map(|decl| {
                decl.child_nodes(NAME)
                    .chain(
                        decl.descendants()
                            .filter(|part| part.kind() == ENUM_NAME)
                            .chain(decl.child_nodes(DECL_ITEM))
                            .filter_map(|declared| declared.child_node(NAME)),
                    )
                    .collect::<Vec<_>>()
            })
            .filter_map(|name| name.first_token_text().map(str::to_owned))
            .filter(|name| {
                self.design()
                    .lookup(ctx.scope, name)
                    .is_none_or(|declared| formals.unread.contains(&declared))
            })
            .map(|name| identifier_key(&name).to_owned())
            .collect()
    }

    /// Whether the type of the declaration `decl` of the body can read
    /// `name` ahead of the body. `decl` names it, and no argument read so
    /// far declares it. The parameters the body declares above `decl` are
    /// declared first, each once, when one of them declares `name`: a later
    /// one reads an earlier one. An argument one of them names is completed
    /// before it. A name of the body that is not read yet makes `decl` wait,
    /// and so does an argument that waits, whether `decl` names it or one of
    /// those parameters does. Any other name is read where it stands,
    /// outward or as the body reads it in its turn.
    fn reads_ahead(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        name: &str,
        decl: &SyntaxNode,
        formals: &mut Formals,
        completing: &mut Vec<ObjectId>,
    ) -> bool {
        let unread = self.unread_names(ctx, node, formals);
        if unread.contains(identifier_key(name)) {
            return false;
        }
        let parameters: Vec<SyntaxNode> = node
            .child_nodes(BLOCK_ITEM)
            .take_while(|item| item.text_range().end <= decl.text_range().start)
            .filter_map(|item| item.child_node(PARAM_DECL))
            .collect();
        let declares = |parameter: &SyntaxNode| {
            plan::param::collect(&ast::ParamDecl::from_syntax(parameter.clone()), false)
                .iter()
                .any(|declared| identifier_key(&declared.name) == identifier_key(name))
        };
        if !parameters.iter().any(declares) {
            return true;
        }
        for parameter in &parameters {
            if formals.has_read(parameter) {
                continue;
            }
            for path in path_names(parameter) {
                let Some(written) = path.first_token_text() else {
                    continue;
                };
                let waits = match self.design().lookup(ctx.scope, written) {
                    Some(named) if !formals.unread.contains(&named) => {
                        !self.complete_ahead(ctx, node, named, formals, completing)
                    }
                    _ => unread.contains(identifier_key(written)),
                };
                if waits {
                    return false;
                }
            }
        }
        for parameter in parameters {
            // Completing an argument one of them names can have read it.
            if formals.has_read(&parameter) {
                continue;
            }
            let held = self.held_diagnostics();
            self.declare_block_parameters(ctx, &parameter);
            formals
                .parameters
                .push((parameter, self.take_diagnostics_from(held)));
        }
        true
    }

    /// Resolves the shared type once for the declarators of this declaration.
    fn declaration_views(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        decl: &SyntaxNode,
        formals: &mut Formals,
    ) -> Vec<(String, View)> {
        // A new local can supply a later parameter or port's width. Complete
        // arguments its type reads. For a separate declaration of a port,
        // complete_ahead handles the dependencies when that port is queried.
        if !formals.incomplete.is_empty()
            && decl.child_nodes(DECL_ITEM).any(|item| {
                item.child_text(NAME)
                    .is_some_and(|name| self.design().lookup(ctx.scope, name).is_none())
            })
        {
            let dimensions: Vec<_> = decl
                .children()
                .filter(|part| part.kind() != DECL_ITEM)
                .chain(
                    decl.child_nodes(DECL_ITEM)
                        .flat_map(|item| item.child_nodes(UNPACKED_DIMENSION)),
                )
                .collect();
            self.prepare_local_types(
                ctx,
                node,
                &dimensions,
                formals,
                "a variable type that needs a later argument declaration",
            );
        }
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
    /// reported where it stands. A parameter declaration already read ahead
    /// of its place for the type of an argument is not read again: the
    /// diagnostics it gave are reported as its reading had.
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
        formals: &mut Formals,
        returns: Option<ObjectId>,
    ) -> (Vec<VariableInitializer>, Vec<Diagnostic>) {
        let mut initializers = Vec::new();
        // The diagnostics of each item in the order of the body, and whether
        // the item is one an initializer can target or name.
        let mut declarations: Vec<(bool, Vec<Diagnostic>)> = Vec::new();
        let mut startup = Vec::new();
        let mut declared_variables = HashSet::new();
        for item in node.child_nodes(BLOCK_ITEM) {
            let Some(decl) = item.child_after_attributes() else {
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
                    let views = self.declaration_views(ctx, node, &decl, formals);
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
                                let completion = formals.incomplete.remove(&object);
                                let before_port = port.is_some() && view.loc.start < first.start;
                                if !(before_port || completion.is_some() || returns == Some(object))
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
                                if before_port {
                                    self.builder
                                        .set_object_declaration(object, view.ty, view.loc);
                                    formals.unread.remove(&object);
                                    formals.preceding.insert(object, view.clone());
                                }
                                if let Some(direction) = completion {
                                    let before = self.held_diagnostics();
                                    self.complete_argument(object, &direction, &view);
                                    startup.extend(self.take_diagnostics_from(before));
                                }
                                if let (Some(Direction::Ref), Some((_, Some(value)))) =
                                    (port, &written)
                                {
                                    let before = self.held_diagnostics();
                                    self.unsupported(
                                        Section::TasksFunctions,
                                        self.loc(value),
                                        "an initializer of the variable declaration of a \
                                         `ref` argument",
                                    );
                                    startup.extend(self.take_diagnostics_from(before));
                                    continue;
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
                        declarations.push((true, diagnostics));
                    }
                }
                EVENT_DECL => self.declare_event(ctx, None, &decl),
                PARAM_DECL => {
                    let read = formals
                        .parameters
                        .iter_mut()
                        .find(|(declared, _)| *declared == decl);
                    if let Some((_, diagnostics)) = read {
                        declarations.push((true, std::mem::take(diagnostics)));
                        continue;
                    }
                    self.prepare_local_types(
                        ctx,
                        node,
                        std::slice::from_ref(&decl),
                        formals,
                        "a parameter that needs a later argument declaration",
                    );
                    self.declare_block_parameters(ctx, &decl);
                    declarations.push((true, self.take_diagnostics_from(held)));
                    formals.parameters.push((decl, Vec::new()));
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
                TF_PORT if node.child_node(ARG_LIST).is_none() => {
                    self.body_port_types(ctx, node, &item, formals, &mut startup);
                    declarations.push((true, self.take_diagnostics_from(held)));
                }
                TF_PORT => {}
                _ => self.unsupported(
                    Section::LocalDeclarations,
                    loc,
                    "a declaration inside a task or a function",
                ),
            }
            declarations.push((false, self.take_diagnostics_from(held)));
        }
        let initialized = !automatic && !initializers.is_empty();
        for (named, diagnostics) in declarations {
            if initialized && named {
                startup.extend(diagnostics);
            } else if let Some(deferred) = &mut self.deferring {
                deferred.extend(diagnostics);
            }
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
    /// §13.5.1), in the scope of the subroutine. The rules of the body that
    /// need neither a type nor a scope (crate::body_rules) are read once
    /// from its syntax before it is lowered: a `break` or a `continue`
    /// outside a loop, a `return` the subroutine does not return and a
    /// timing control in a function, each reported where it stands as
    /// lowering meets it. The block labels of the body are names of its
    /// scope, so a `disable` in the body finds them. What the declaration
    /// did not read is reported with the body. Static initializer
    /// diagnostics are reported when those initializers are lowered.
    /// Returns how many bodies were lowered.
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
            in_function: self.design().subroutine(id).kind != SubroutineKind::Task,
            ..ctx
        };
        let body_kind = match self.design().subroutine(id).kind {
            SubroutineKind::Task => Body::Task,
            SubroutineKind::Function { returns: None } => Body::Function { void: true },
            SubroutineKind::Function { returns: Some(_) } => Body::Function { void: false },
        };
        let statements: Vec<ast::Stmt> = node.children().filter_map(ast::Stmt::cast).collect();
        let enclosing = self
            .refusals
            .replace(body_rules::refusals(body_kind, statements.iter().cloned()));
        self.bodies.push(id);
        self.declare_block_names(own, &node);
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
        self.refusals = enclosing;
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
            if let Some(comma) = list.trailing_comma() {
                actuals.push(Actual {
                    name: None,
                    expr: None,
                    loc: self.token_loc(&comma),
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
            if supplied.is_some() {
                let takes = match direction {
                    Direction::Output => "an output argument",
                    Direction::Inout => "an inout argument",
                    Direction::Ref => "a `ref` argument",
                    Direction::Input => "",
                };
                match direction {
                    Direction::Output | Direction::Inout if !self.is_lvalue(expr) => {
                        valid = false;
                        self.actual_error(
                            expr,
                            Code::Call,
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
                        self.actual_error(
                            expr,
                            Code::Call,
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

    /// A `return` statement (IEEE 1800 §12.8, §9.3.2): it ends the
    /// call of the task or the function it stands in. A function returns
    /// the value written, a task and a function declared `void` return
    /// none. It stands in the body of a subroutine and not in a fork-join
    /// block of the body; elsewhere each is an error at the keyword. Which
    /// of these the statement refuses is read from the syntax of the process
    /// or of the body before its statements are lowered.
    pub(crate) fn return_stmt(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let loc = self.loc(node);
        let rules: Vec<Rule> = self
            .refused(loc)
            .iter()
            .map(|refusal| refusal.rule)
            .collect();
        match rules.iter().find(|rule| placement(rule)) {
            Some(Rule::ReturnInFork) => self.error(
                Code::Jump,
                loc,
                "`return` cannot be used inside a fork-join block of the body of a task or a \
                 function (IEEE 1800 §9.3.2)"
                    .to_owned(),
            ),
            Some(Rule::ReturnOutsideBody) => self.error(
                Code::Jump,
                loc,
                "`return` can only be used in the body of a task or a function (IEEE 1800 \
                 §12.8)"
                    .to_owned(),
            ),
            _ => {}
        }
        let statement = ast::ReturnStmt::from_syntax(node.clone());
        let value = statement.value().map(|value| self.lower_expr(ctx, &value));
        match rules.iter().find(|rule| !placement(rule)) {
            Some(Rule::ReturnsWithValue) => {
                let task = self
                    .bodies
                    .last()
                    .is_some_and(|id| self.design().subroutine(*id).kind == SubroutineKind::Task);
                if task {
                    self.error(
                        Code::Jump,
                        loc,
                        "a task returns no value: `return;` stands alone in a task (IEEE 1800 \
                         §12.8)"
                            .to_owned(),
                    );
                } else {
                    self.error(
                        Code::Jump,
                        loc,
                        "a function declared `void` returns no value (IEEE 1800 §13.4)".to_owned(),
                    );
                }
            }
            Some(Rule::ReturnsWithoutValue) => self.error(
                Code::Jump,
                loc,
                "a function returns a value: `return expression;` (IEEE 1800 §13.4.1)".to_owned(),
            ),
            _ => {}
        }
        StmtKind::Return(value)
    }
}

/// Whether a rule of `return` is one of where it stands, rather than of the
/// value it returns.
fn placement(rule: &Rule) -> bool {
    matches!(rule, Rule::ReturnOutsideBody | Rule::ReturnInFork)
}

/// How many arguments a subroutine takes, in words.
fn argument_count(count: usize) -> String {
    match count {
        0 => "no arguments".to_owned(),
        1 => "1 argument".to_owned(),
        count => format!("{count} arguments"),
    }
}
