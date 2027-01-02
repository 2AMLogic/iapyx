//! Tasks and functions (IEEE 1364-2005 clause 10; IEEE 1800 clause 13):
//! what a declaration elaborates to, how a call binds its arguments to the
//! subroutine it names, and `return`.

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode};

use super::decl::{Scan, View};
use super::hierarchical::{Braces, Typed};
use super::{direction_of, plan, Ctx, Elaborator, NonValueName};
use crate::body_rules::{self, Body, Rule};
use crate::design::{
    Argument, Callee, Code, Direction, Expr, ExprId, ExprKind, Initializer, Loc, ObjKind, Object,
    ObjectId, Scope, ScopeId, ScopeKind, Section, Select, Stmt, StmtKind, Subroutine, SubroutineId,
    SubroutineKind, Type, TypeId,
};
use crate::elab::{Diagnostic, Severity};
use crate::typing::const_fn::ArgumentType;
use crate::typing::scope::identifier_key;
use crate::typing::{ArrayDimension, DataType, Range};

/// A task or a function whose declaration elaboration read. Its body is
/// lowered once every subroutine of the scope is declared, so that a body
/// can call one written after it.
#[derive(Clone)]
pub(crate) struct Declared {
    pub id: SubroutineId,
    /// The scope of its arguments and of the variables its body declares.
    pub own: ScopeId,
    /// Calls in automatic initializers become reachable with this subroutine.
    initializer_calls: HashSet<SubroutineId>,
}

/// A task or a function no call reached when its scope was lowered, kept
/// with the place it is lowered in: a call through a hierarchy can reach
/// it once every scope is lowered.
#[derive(Clone)]
pub(crate) struct Unreached {
    pub ctx: super::Ctx,
    pub declared: Declared,
    /// What the declaration reported, which a call that reaches it publishes.
    pub deferred: Vec<Diagnostic>,
}

/// Where a call is written, which decides what it may call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallSite {
    /// In an expression, which takes the value of the call.
    Value,
    /// As a statement or a step of a `for` header, where nothing takes a
    /// value and a task may stand.
    Statement,
    /// Under `void'` as a statement (IEEE 1800 §13.4.1, A.6.10): a
    /// function, whose value the cast does without, and no task.
    VoidCast,
}

/// Actuals and restrictions at a user call site. A hierarchical call retains
/// them until its path resolves to a subroutine.
#[derive(Clone, Debug)]
pub(super) struct HeldCall {
    /// Where the call is written.
    ctx: Ctx,
    actuals: Vec<Actual>,
    with_clause: Option<Loc>,
    site: CallSite,
    verilog_2005: bool,
    body: Body,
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
    /// The type of the object, where a declaration of the body completes
    /// the argument with one that is not the type of `view`.
    completed: Option<TypeId>,
    /// A direction declaration with an implicit type can be completed by
    /// a separate variable declaration.
    can_complete: bool,
    /// The default value the header writes for the argument, whatever its
    /// direction (IEEE 1800 §13.5.3), read as IEEE 1800.
    default: Option<SyntaxNode>,
    /// Whether the argument is `const ref` (IEEE 1800 §13.5.2).
    constant: bool,
}

/// The arguments of a subroutine declared so far, in order.
#[derive(Default)]
struct Formals {
    /// Whether the subroutine is `automatic`, and each argument with it.
    automatic: bool,
    arguments: Vec<Argument>,
    /// The default values the header writes, each with the position of its
    /// argument. They are lowered once the body's variables are declared.
    defaults: Vec<(usize, SyntaxNode)>,
    /// The arguments a variable declaration of the body can complete, each
    /// as its direction declaration writes it.
    incomplete: HashMap<ObjectId, View>,
    /// The ports of the body, each with a name it declares, whose types
    /// elaboration has not read, for [`Elaborator::check_port_types`].
    unchecked: Vec<(SyntaxNode, SyntaxNode, Direction)>,
}

/// What the ports of one declaration of the body write, which a port that
/// inherits its type takes from the port before it.
#[derive(Clone)]
struct PortHeader {
    direction: Direction,
    /// Whether the direction is `const ref`; a name that writes no
    /// direction inherits it.
    constant: bool,
    /// The written type, with no dimensions after a name.
    view: View,
    /// Whether elaboration read the dimensions of the type. It does not
    /// where one names what the body declares.
    evaluated: bool,
    /// Whether a variable declaration can complete the port.
    can_complete: bool,
}

/// One actual argument of a call.
#[derive(Clone, Debug)]
struct Actual {
    /// The argument as written, absent only for a trailing comma.
    argument: Option<ast::Arg>,
    /// The expression written, `None` for an argument the call leaves out:
    /// an empty one, `,`, `.b()`, or the comma that ends the list, `(a,)`.
    expr: Option<ExprId>,
    loc: Loc,
}

impl Actual {
    fn name(&self) -> Option<&str> {
        self.argument.as_ref().and_then(ast::Arg::name)
    }
}

impl HeldCall {
    /// The caller supplies these expressions. Omitted arguments take
    /// defaults in the declaration's scope (IEEE 1800 §13.5.3).
    pub(super) fn supplied(&self) -> impl Iterator<Item = (ExprId, &ast::Arg)> {
        self.actuals
            .iter()
            .filter_map(|actual| Some((actual.expr?, actual.argument.as_ref()?)))
    }
}

/// Every port the body of a task or a function declares, `input a;` and
/// `output q = a;` alike, in the order of the body: a declaration that
/// names several ports, `input a, b;`, gives one node per port.
fn body_ports(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    node.child_nodes(BLOCK_ITEM)
        .flat_map(|item| item.child_nodes(TF_PORT))
}

/// The parser keeps a rejected default inside the SystemVerilog declarator
/// or directly on the Verilog-2005 port.
fn rejected_port_default(port: &SyntaxNode) -> Option<SyntaxNode> {
    port.child_node(DECL_ITEM)
        .as_ref()
        .unwrap_or(port)
        .child_node(REJECTED_PORT_DEFAULT)
}

/// What the body declares its ports in: a task, a function or a
/// constructor, and the clause of IEEE 1800-2017 that derives its body.
fn body_kind(node: &SyntaxNode) -> (&'static str, &'static str) {
    let constructor = node
        .child_node(NAME)
        .and_then(|name| name.descendant_tokens().last())
        .is_some_and(|token| token.kind() == KW_new);
    match node.kind() {
        TASK_DECL => ("task", "A.2.7"),
        _ if constructor => ("function", "A.1.9"),
        _ => ("function", "A.2.6"),
    }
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

/// The names the block items of a task or a function declare, by key.
fn body_names(node: &SyntaxNode) -> HashSet<String> {
    node.child_nodes(BLOCK_ITEM)
        .flat_map(|item| item.descendants().collect::<Vec<_>>())
        .filter(|part| matches!(part.kind(), NAME | ENUM_NAME))
        .filter_map(|name| {
            name.first_token_text()
                .map(|text| identifier_key(text).to_owned())
        })
        .collect()
}

/// The variable a declaration of the body declares with the type of `view`.
fn variable(ctx: Ctx, name: &str, view: &View, automatic: bool) -> Object {
    Object {
        name: name.to_owned(),
        scope: ctx.scope,
        kind: ObjKind::Var,
        ty: view.ty,
        port: None,
        implicit: false,
        automatic,
        net: None,
        loc: view.loc,
    }
}

/// The later of two positions, then the earlier.
pub(super) fn later_of(a: Loc, b: Loc) -> (Loc, Loc) {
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
        // A diagnostic of the declaration waits until a call reaches the
        // subroutine; a declaration nothing declares is reported at once,
        // and so is a name declared twice, which is the program's error and
        // not the call's.
        self.deferring = Some(Vec::new());
        let declared = self.declare_subroutine_declaration(ctx, node);
        let held = self.deferring.take().expect("deferring");
        // Declaration order, like a duplicate name, is independent of
        // whether a call reaches this subroutine.
        let (immediate, waiting): (Vec<_>, Vec<_>) = held.into_iter().partition(|diagnostic| {
            diagnostic.code == Code::Duplicate
                || (diagnostic.code == Code::Undeclared
                    && diagnostic.section == Some(Section::AggregateTypes))
        });
        for diagnostic in immediate {
            self.report(diagnostic);
        }
        match declared {
            Some((id, initializers, unconditional)) => {
                self.deferred.insert(id, waiting);
                // Lifetime violations and startup initializers are checked
                // even when no call reaches the subroutine.
                for diagnostic in unconditional {
                    self.report(diagnostic);
                }
                Some(PendingInitializers {
                    id,
                    node: node.clone(),
                    initializers,
                })
            }
            None => {
                for diagnostic in waiting {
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
        let (what, clause) = body_kind(node);
        // One declaration can name several ports, `input a, b;`, and is
        // reported once, at its first.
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

    /// A default value written after a port the body of a task or a
    /// function declares, `task t; input a = 1;` and `output q = a;` alike,
    /// is a syntax error at the default, in both languages: in Verilog-2005
    /// the grammar of a port declaration of a body gives no value (IEEE
    /// 1364-2005 A.2.4, A.2.5), and IEEE 1800, whose grammar permits the
    /// expression (IEEE 1800-2017 A.2.3, A.2.7), allows a default in a
    /// declaration of the ANSI style alone (§13.5.3). Icarus
    /// Verilog refuses it where Verilator reads the declaration and takes
    /// no default from it. The rejected expression supplies the location
    /// of the diagnostic. Each port is reported once. As for a default of
    /// Verilog-2005 ([`Self::refuse_verilog_2005_defaults`]), the error is
    /// of the text and not of the design, so each task and function a file
    /// writes is checked, once: in a generate branch the design does not
    /// take and in a definition no instance reaches too, whether or not a
    /// call reaches the subroutine.
    pub(super) fn refuse_body_port_defaults(&mut self, node: &SyntaxNode) {
        let (what, _) = body_kind(node);
        for port in body_ports(node) {
            if let Some(written) = rejected_port_default(&port) {
                let at = self.loc(&written);
                self.error(
                    Code::Syntax,
                    at,
                    format!(
                        "a port the body of a {what} declares takes no default value (IEEE \
                         1364-2005 A.2.4, A.2.5; IEEE 1800-2017 §13.5.3)"
                    ),
                );
            }
        }
    }

    /// Read as Verilog-2005, a default value of an argument of the header
    /// is a syntax error at the default: the grammar of a port of a task or
    /// a function gives none (IEEE 1364-2005 A.2.4, A.2.5; IEEE 1800 A.2.4,
    /// A.2.5), as Icarus Verilog refuses it where Verilator reads it. A
    /// default of a port of the body is refused in either language by
    /// [`Self::refuse_body_port_defaults`]. The parser reads it as an
    /// expression after the name of the port. The error is of the text and
    /// not of the design, so each task and function a file writes is
    /// checked, once: in a generate branch the design does not take and in
    /// a definition no instance reaches too, whether or not a call reaches
    /// the subroutine.
    pub(super) fn refuse_verilog_2005_defaults(&mut self, node: &SyntaxNode) {
        if node.language().is_systemverilog() {
            return;
        }
        // The ports of the header alone: a port of the body is refused in
        // either language by the check that reads it.
        for port in node
            .child_nodes(ARG_LIST)
            .flat_map(|list| list.child_nodes(TF_PORT))
        {
            if let Some(written) = rejected_port_default(&port) {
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

    /// Read as Verilog-2005, a variable declaration assignment in a task,
    /// a function or a block is a syntax error at its `=`: a task and a
    /// function declare their variables as a block does, and the grammar of
    /// a block item gives no assignment (IEEE 1364-2005 §9.8.1, A.2.4), as
    /// Icarus Verilog refuses it where Verilator reads it. `node` is the
    /// task, the function or the block, and only the declarations directly
    /// in it are read: a block inside it is checked as a node of its own.
    /// As for a default ([`Self::refuse_verilog_2005_defaults`]), each one
    /// a file writes is checked, once; lowering reads no initializer there.
    pub(super) fn refuse_verilog_2005_initializers(&mut self, node: &SyntaxNode) {
        if node.language().is_systemverilog() {
            return;
        }
        let message = match node.kind() {
            FUNCTION_DECL | TASK_DECL => {
                "a variable declaration assignment inside a task or a function requires \
                 SystemVerilog (IEEE 1364-2005 A.2.4)"
            }
            _ => "a variable declaration assignment inside a block requires SystemVerilog",
        };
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
                self.error(Code::Syntax, self.token_loc(&token), message.to_owned());
            }
        }
    }

    /// Read as Verilog-2005, a declaration in a block without a name is a
    /// syntax error at the first declaration of the block: in the grammar
    /// of a block a block item declaration follows a block identifier, so a
    /// block that declares has a name (IEEE 1364-2005 §9.8.1), as Icarus
    /// Verilog refuses it where Verilator reads it. `node` is the block,
    /// and one report is made for it whatever it declares, where Icarus
    /// Verilog reports each: a block inside it is checked as a node of its
    /// own, and a declaration before the statement of a task or of a
    /// function is none of a block. As for a default
    /// ([`Self::refuse_verilog_2005_defaults`]), each block a file writes
    /// is checked, once; lowering opens its scope and reports none again.
    pub(super) fn refuse_verilog_2005_unnamed_block_declarations(&mut self, node: &SyntaxNode) {
        if node.language().is_systemverilog() || node.child_node(NAME).is_some() {
            return;
        }
        if let Some(first) = node.child_node(BLOCK_ITEM) {
            self.error(
                Code::Syntax,
                self.loc(&first),
                "a declaration in a block without a name requires SystemVerilog".to_owned(),
            );
        }
    }

    /// One task or function. Its name shares the namespace of the scope
    /// with every object, block label, instance and generate block of it,
    /// so a second declaration of it is reported at the later one. The
    /// arguments are the ones the header lists, or the declarations of the
    /// body; a function's return variable takes the type its header
    /// writes, a bit when it writes none, and a function declared `void`
    /// has none. The default value of an argument is lowered in the scope
    /// of the subroutine, as the body is.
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
            // A typedef the plan reads says where its name is written.
            Some(NonValueName::Typedef {
                read: Some((previous, _)),
            }) => {
                let (later, first) = later_of(loc, *previous);
                self.duplicate_object(&name, later, first);
                return None;
            }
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
            kind: ScopeKind::Subroutine,
            name: name.clone(),
            parent: Some(ctx.scope),
            instance: ctx.instance,
            objects: Vec::new(),
            loc,
        });
        // The names of the blocks the body declares are names of the scope
        // of the subroutine for the whole of the scope (IEEE 1800-2017
        // §3.13 f), §23.9)), so the header reads them as the body does. One
        // the body declares twice is reported with the body.
        let held = self.held_diagnostics();
        self.declare_block_names(own, node);
        drop(self.take_diagnostics_from(held));
        let inner = Ctx {
            scope: own,
            in_process: true,
            ..ctx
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
        let mut formals = Formals {
            automatic,
            ..Formals::default()
        };
        let unread = match &header.ports {
            Some(list) => {
                self.header_arguments(inner, list, &mut formals);
                None
            }
            None => self.body_arguments(inner, node, &mut formals),
        };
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
                    automatic,
                    net: None,
                    loc,
                })
            });
            SubroutineKind::Function { returns }
        };
        let signature_diagnostics = self.held_diagnostics();
        let returns = match kind {
            SubroutineKind::Function { returns } => returns,
            SubroutineKind::Task => None,
        };
        let (initializers, mut startup) =
            self.body_variables(inner, node, automatic, &mut formals, returns);
        self.check_port_types(inner, &formals);
        if let Some(unread) = unread {
            let reported = self
                .deferring
                .iter()
                .flatten()
                .chain(&startup)
                .any(|diagnostic| diagnostic.severity == Severity::Error);
            if !reported {
                self.report_unread_arguments(loc, unread);
            }
        }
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
        let mut unconditional = startup;
        if !automatic {
            for arg in formals
                .arguments
                .iter()
                .filter(|arg| arg.direction == Direction::Ref)
            {
                unconditional.push(Diagnostic::error(
                    Code::Port,
                    arg.loc,
                    format!(
                        "reference argument `{}` requires an automatic subroutine (IEEE 1800 §13.5.2)",
                        arg.name
                    ),
                ));
            }
        }
        let Formals {
            mut arguments,
            defaults,
            ..
        } = formals;
        // A default value is lowered once, in the scope of the subroutine
        // and as the body is, so it names the arguments and the variables
        // of the body as a statement of the body does. A name an argument
        // declared before the default and the scope that declares the
        // subroutine both know is the argument, the local item (IEEE
        // 1800-2017 §23.9); the names the subroutine does not declare are
        // read where it is declared (§13.5.3). The constant evaluator reads
        // a default by the same rule (`SignatureScope` in
        // `typing/const_fn.rs`). A call that leaves the argument out
        // passes it, whatever the direction of the argument (§13.5.3);
        // the checks of an actual of an `output`, an `inout` or a `ref`
        // argument are made where the call passes it (`bind_arguments`).
        // A default is the source of an assignment to its argument, and is
        // typed as one here, once, where it is declared: two calls that
        // use it read the same expression.
        for (index, default) in defaults {
            let expr = self.lower_expr(inner, &default);
            let target = self.object_type(arguments[index].object);
            self.check_value(inner, &default, expr, Some(&target), Code::Assignment);
            arguments[index].default = Some(expr);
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
        Some((id, initializers, unconditional))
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
                self.fixed_slices.clear();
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
        if target.is_error()
            || matches!(self.design().expr(value).kind, ExprKind::Unsupported)
                && !self.is_reference(value)
        {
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
        let mut depth_limited = false;
        let queried = self.expression_query(ctx, &[value], node, |evaluator| {
            let ty = evaluator.type_of(node);
            depth_limited = evaluator.depth_limited();
            ty
        });
        let mut retype = None;
        let queried = match queried {
            Ok(ty) => Some(ty),
            Err(found) => {
                if quiet {
                    if !depth_limited {
                        retype = self.retype_assignment(ctx, value, node, false);
                    }
                    for diagnostic in found {
                        if diagnostic.code != Code::Unsupported
                            && !self.reads_reference_at(diagnostic.loc)
                        {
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
        let source = if self.awaits_type(value) {
            Some(Typed::Awaited(value))
        } else {
            self.checked_slice_type(value).or(queried).map(Typed::Known)
        };
        self.finish_assignment(
            ctx,
            Typed::Known(target),
            source,
            Braces::default(),
            node,
            retype,
        );
    }

    /// Query an initializer, array connection or bound in its lexical scope.
    /// Calls and reads of a function's return variable have separate lookups
    /// (§13.4). The actuals take the types of the elaborated formals.
    pub(super) fn expression_query<T>(
        &self,
        ctx: Ctx,
        lowered: &[ExprId],
        node: &SyntaxNode,
        read: impl FnOnce(&mut crate::typing::Evaluator<'_>) -> T,
    ) -> Result<T, Vec<Diagnostic>> {
        let loc = self.loc(node);
        let mut formals = Vec::new();
        for &root in lowered {
            for expr in self.design().walk_expr(root) {
                self.record_formals(expr, &mut formals);
            }
        }
        let lowered = plan::Lowered {
            fixed_slices: &self.fixed_slices,
            hierarchical: &[],
            formals: &formals,
            untaken: self.untaken_branch(),
        };
        self.with_expression_site(ctx, loc, |site| {
            plan::query_expression_resolved(self.hierarchy, ctx.plan_scope, site, lowered, read)
        })
    }

    /// The types of the arguments of each function the expression calls, as
    /// its declaration elaborated them: a body declaration that completes
    /// one reads the parameters of the body (IEEE 1800 §13.3, §13.4).
    pub(super) fn record_formals(&self, expr: &Expr, formals: &mut Vec<plan::Formals>) {
        let ExprKind::Call {
            callee: Callee::Function(id),
            ..
        } = expr.kind
        else {
            return;
        };
        let Some(node) = self.subroutine_nodes.get(&id) else {
            return;
        };
        if formals.iter().any(|(known, _)| known == node) {
            return;
        }
        let types = self
            .design()
            .subroutine(id)
            .arguments
            .iter()
            .map(|argument| {
                (
                    identifier_key(&argument.name).to_owned(),
                    self.object_type(argument.object),
                )
            })
            .collect();
        formals.push((node.clone(), types));
    }

    /// A slice of an unpacked array of fixed size has constant bounds in
    /// the direction of the array, or a constant positive width (IEEE 1800
    /// §7.4.6). Check the operands before supplying the resulting array
    /// type to the enclosing expression.
    pub(super) fn check_fixed_slice(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        base: ExprId,
        bounds: &[(SyntaxNode, ExprId)],
        select: &Select,
    ) {
        let Some(DataType::Array(mut array)) = self.checked_slice_type(base) else {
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
            let queried = self.expression_query(ctx, &[*operand], bound, |evaluator| {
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
                .expression_query(ctx, &[*operand], bound, |evaluator| {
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
        self.fixed_slices
            .push((node.clone(), DataType::Array(array)));
    }

    /// The declared type of an object or function result, or the type of
    /// an element or validated slice of a fixed array (§7.4.5, §7.4.6).
    /// An initializer or array connection reads a slice as
    /// `check_fixed_slice` validated it, where `stored_type` computes
    /// one from the lowered bounds for a statement. The indices of a chain
    /// of selects are read from its name outwards, without a frame per
    /// index.
    fn checked_slice_type(&self, expr: ExprId) -> Option<DataType> {
        let (base, indices) = self.trailing_indices(expr);
        let sliced = self.design().expr(base);
        let mut ty = match sliced.kind {
            ExprKind::Select { .. } => {
                let end = sliced.loc.end;
                self.fixed_slices
                    .iter()
                    .rev()
                    .find(|(select, _)| select.text_range().end.as_u32() == end)
                    .map(|(_, ty)| ty.clone())
            }
            _ => self.stored_type(base),
        };
        for _ in 0..indices {
            ty = Some(ty?.array()?.element_type());
        }
        ty
    }

    /// Declares one argument in the scope of the subroutine, before the next
    /// one is read: the type of a later argument can name it, as `input
    /// logic [$bits(a)-1:0] b` after `input int a` does (IEEE 1800 §13.3,
    /// §13.4).
    fn declare_formal(&mut self, ctx: Ctx, formal: Formal, formals: &mut Formals) {
        let Formal {
            name,
            direction,
            view,
            completed,
            can_complete,
            default,
            constant,
        } = formal;
        let loc = view.loc;
        let object = self.declare(Object {
            name: name.clone(),
            scope: ctx.scope,
            kind: ObjKind::Var,
            ty: completed.unwrap_or(view.ty),
            port: Some(direction),
            implicit: false,
            automatic: formals.automatic,
            net: None,
            loc,
        });
        let Some(object) = object else {
            return;
        };
        if can_complete {
            formals.incomplete.insert(object, view);
        }
        if let Some(default) = default {
            formals.defaults.push((formals.arguments.len(), default));
        }
        if constant {
            self.const_ref_formals.insert(object);
        }
        if direction == Direction::Ref {
            self.ref_formals.insert(object);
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
    /// name inherits the whole declaration before it, and is of type `logic`
    /// when it is the first (IEEE 1800 §13.3, §13.4). The default value of
    /// an argument is read, of an `input`, an `output`, an `inout` or a
    /// `ref` one alike (IEEE 1800 §13.5.3); a call that passes the default
    /// checks it as an actual of its direction
    /// ([`Self::bind_arguments`]). Read as Verilog-2005, a default is
    /// refused with the declaration.
    fn header_arguments(&mut self, ctx: Ctx, list: &ast::ArgList, formals: &mut Formals) {
        let mut previous: Option<(Direction, View)> = None;
        let mut constant = false;
        for port in list.ports() {
            let node = port.syntax();
            // Read as Verilog-2005, a port of the header is a name alone.
            let item = node.child_node(DECL_ITEM);
            let loc = item
                .as_ref()
                .and_then(|item| item.child_node(NAME))
                .or_else(|| node.child_node(NAME))
                .map_or_else(|| self.loc(node), |name| self.loc(&name));
            let default = port.default_value();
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
            // A name without a direction inherits `const` with it.
            if port.direction().is_some() {
                constant = port.is_const();
            }
            let base = match &previous {
                Some((_, view)) if port.inherits_type() => view.clone(),
                _ => {
                    let scan = self.port_scan(node, direction);
                    self.view(ctx, node, &scan, None)
                }
            };
            let item = item.unwrap_or_else(|| node.clone());
            let view = self.with_unpacked(ctx, &base, &item);
            previous = Some((direction, base));
            let formal = Formal {
                name,
                direction,
                view: View { loc, ..view },
                completed: None,
                can_complete: false,
                default,
                constant,
            };
            self.declare_formal(ctx, formal, formals);
        }
    }

    /// The direction declarations of a non-ANSI task or function (IEEE
    /// 1800 §13.3, §13.4). A separate variable declaration completes an
    /// implicit type, and the declarations between can name the argument, so
    /// each argument is declared with its final type. The typing layer finds
    /// those types, as it does for a constant call ([`plan::argument_types`]).
    ///
    /// Returns what that reading reported when it left an argument without a
    /// type, for [`Self::report_unread_arguments`].
    fn body_arguments(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        formals: &mut Formals,
    ) -> Option<Vec<Diagnostic>> {
        let ports: Vec<_> = node
            .child_nodes(BLOCK_ITEM)
            .flat_map(|item| item.child_nodes(TF_PORT).collect::<Vec<_>>())
            .collect();
        if ports.is_empty() {
            return None;
        }
        let loc = self.loc(node);
        let site = plan::Site {
            reference: Some(loc),
            in_specparam: false,
            declaration: &|_, _| None,
        };
        let read = plan::argument_types(self.hierarchy, ctx.plan_scope, node, site);
        let mut types = read.found.unwrap_or_default().into_iter();
        let body = body_names(node);
        let mut unread = false;
        for item in node.child_nodes(BLOCK_ITEM) {
            let mut previous = None;
            for port in item.child_nodes(TF_PORT) {
                let types = types.next().unwrap_or_default();
                unread |= matches!(types.ty, None | Some(DataType::Error))
                    && ast::TfPort::from_syntax(port.clone()).name().is_some();
                previous = Some(self.read_port(ctx, port, previous, &types, &body, formals));
            }
        }
        unread.then_some(read.diagnostics)
    }

    /// Whether a path in one of `written`, parts of the type of a port,
    /// names what the body declares and elaboration has not declared yet.
    fn names_undeclared(
        &self,
        ctx: Ctx,
        written: impl Iterator<Item = SyntaxNode>,
        body: &HashSet<String>,
    ) -> bool {
        written
            .flat_map(|part| path_names(&part).collect::<Vec<_>>())
            .any(|name| {
                name.first_token_text().is_some_and(|text| {
                    body.contains(identifier_key(text))
                        && self.design().lookup(ctx.scope, text).is_none()
                })
            })
    }

    /// Declares the arguments of one port of the body, whose types the
    /// typing layer read as `types`, and gives what the port after it in the
    /// same declaration inherits. Elaboration reads the written type itself,
    /// and reports what is wrong with it, unless a dimension or type reference
    /// names a declaration of the body that is not installed yet.
    fn read_port(
        &mut self,
        ctx: Ctx,
        syntax: SyntaxNode,
        previous: Option<PortHeader>,
        types: &ArgumentType,
        body: &HashSet<String>,
        formals: &mut Formals,
    ) -> PortHeader {
        let port = ast::TfPort::from_syntax(syntax.clone());
        let direction = port
            .direction()
            .and_then(direction_of)
            .or(previous.as_ref().map(|header| header.direction))
            .unwrap_or(Direction::Input);
        let constant = match port.direction() {
            Some(_) => port.is_const(),
            None => previous.as_ref().is_some_and(|header| header.constant),
        };
        let inherited = previous.filter(|_| port.inherits_type());
        let header = match inherited {
            Some(header) => PortHeader {
                direction,
                constant,
                ..header
            },
            None => {
                let scan = self.port_scan(&syntax, direction);
                let written = syntax
                    .children()
                    .filter(|part| !matches!(part.kind(), DECL_ITEM | REJECTED_PORT_DEFAULT));
                let evaluated =
                    !(scan.takes_type_from_typing() && self.names_undeclared(ctx, written, body));
                let view = if evaluated {
                    self.view(ctx, &syntax, &scan, None)
                } else {
                    self.unevaluated_view(&syntax, &scan)
                };
                let can_complete = !view.typed
                    && !view.reg
                    && !syntax
                        .children_with_tokens()
                        .any(|part| part.kind() == KW_var);
                PortHeader {
                    direction,
                    constant,
                    view,
                    evaluated,
                    can_complete,
                }
            }
        };
        // Read as Verilog-2005, the name is a node of its own.
        let names: Vec<_> = syntax
            .child_nodes(DECL_ITEM)
            .filter_map(|decl| Some((decl.clone(), decl.child_node(NAME)?)))
            .chain(syntax.child_nodes(NAME).map(|name| (name.clone(), name)))
            .collect();
        for (decl, name_node) in names {
            let name = name_node.first_token_text().unwrap_or_default().to_owned();
            let loc = self.loc(&name_node);
            let dimensions = decl.children().filter(|part| part.kind() != NAME);
            let view = if header.evaluated && !self.names_undeclared(ctx, dimensions, body) {
                self.with_unpacked(ctx, &header.view, &decl)
            } else {
                formals
                    .unchecked
                    .push((syntax.clone(), decl.clone(), direction));
                // A deferred unpacked dimension must not replace a base
                // type elaboration already rejected, as in `type(a) [1:0] b[D]`.
                let ty = if header.evaluated && self.design().r#type(header.view.ty).is_error() {
                    header.view.ty
                } else {
                    self.typed_argument(types.declared.as_ref())
                };
                View {
                    ty,
                    ..header.view.clone()
                }
            };
            // An argument elaboration refused keeps the error type.
            let completed = types
                .ty
                .as_ref()
                .filter(|ty| {
                    header.can_complete
                        && types.declared.as_ref() != Some(*ty)
                        && !self.design().r#type(view.ty).is_error()
                })
                .and_then(plan::elaborated_type)
                .map(|ty| self.builder.add_type(ty));
            let formal = Formal {
                name,
                direction,
                view: View { loc, ..view },
                completed,
                can_complete: header.can_complete,
                default: None,
                constant,
            };
            self.declare_formal(ctx, formal, formals);
        }
        header
    }

    /// What a port writes of its type. The `const` of `const ref` is part
    /// of the direction (IEEE 1800 §13.5.2): it declares no const variable.
    fn port_scan(&mut self, port: &SyntaxNode, direction: Direction) -> Scan {
        let mut scan = self.scan(port);
        if direction == Direction::Ref {
            scan.read_const_as_direction();
        }
        scan
    }

    /// Reads the type of each port that named what was not declared yet,
    /// once the body's declarations are, for what is wrong with it: a bound
    /// that is not a constant, or a range on a type that takes none. The
    /// argument keeps the type it was declared with.
    fn check_port_types(&mut self, ctx: Ctx, formals: &Formals) {
        for (port, decl, direction) in &formals.unchecked {
            let scan = self.port_scan(port, *direction);
            let view = self.view(ctx, port, &scan, None);
            self.with_unpacked(ctx, &view, decl);
        }
    }

    /// The type the typing layer read for an argument, as the design holds
    /// it; the error type where it read none.
    fn typed_argument(&mut self, ty: Option<&DataType>) -> TypeId {
        let ty = ty.and_then(plan::elaborated_type).unwrap_or(Type::ERROR);
        self.builder.add_type(ty)
    }

    /// Reports why an argument has no type, where nothing else that was
    /// read of the subroutine is in error: a circular completion, which each
    /// declaration read on its own does not show.
    fn report_unread_arguments(&mut self, loc: Loc, diagnostics: Vec<Diagnostic>) {
        if !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
        {
            self.unsupported(
                Section::TasksFunctions,
                loc,
                "a task or a function with an argument whose type is not elaborated yet",
            );
        }
        for diagnostic in diagnostics {
            self.report(diagnostic);
        }
    }

    /// Resolves the shared type once for the declarators of this declaration.
    fn declaration_views(&mut self, ctx: Ctx, decl: &SyntaxNode) -> Vec<(String, View)> {
        let mut base = None;
        decl.child_nodes(DECL_ITEM)
            .filter_map(|item| {
                let name_node = item.child_node(NAME)?;
                let name = name_node.first_token_text()?;
                let base =
                    base.get_or_insert_with(|| self.variable_view(ctx, decl, &self.scan(decl)));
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
        formals: &mut Formals,
        returns: Option<ObjectId>,
    ) -> (Vec<VariableInitializer>, Vec<Diagnostic>) {
        let mut initializers = Vec::new();
        let mut declarations = Vec::new();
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
                    let variable_decl = ast::VarDecl::from_syntax(decl.clone());
                    let stored = match variable_decl.lifetime() {
                        Some("automatic") => true,
                        Some("static") => false,
                        _ => automatic,
                    };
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
                                let completion = formals.incomplete.remove(&object);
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
                                let object = self.declare(variable(ctx, &name, &view, stored));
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
                EVENT_DECL => self.declare_event(ctx, None, &decl, automatic),
                PARAM_DECL => {
                    self.declare_block_parameters(ctx, &decl);
                    declarations.extend(self.take_diagnostics_from(held));
                }
                TYPEDEF_DECL => {
                    self.declare_typedef_name(ctx, &ast::TypedefDecl::from_syntax(decl), None);
                    self.unsupported(
                        Section::AggregateTypes,
                        loc,
                        "a typedef in a task or a function",
                    );
                }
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
        let declared = port.loc;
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
        // A variable declared above its direction declares the argument
        // where it stands, so a declaration of the body between the two
        // reads it (IEEE 1800-2017 §6.5, §13.3, §13.4).
        if data.loc.unit == declared.unit && data.loc.start < declared.start {
            self.builder.set_object_declaration(object, ty, data.loc);
        } else {
            self.builder.set_object_type(object, ty);
        }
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
    /// scope, declared with the subroutine for its header to read, so a
    /// `disable` in the body finds them; one the body declares twice is
    /// reported here. What the declaration did not read is reported with
    /// the body. Static initializer diagnostics are reported when those
    /// initializers are lowered. Returns how many bodies were lowered. A
    /// subroutine no call reaches keeps its body out of the design; it is
    /// kept with the diagnostics of its declaration for
    /// [`Self::lower_reached_later`].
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
        for declared in pending {
            let deferred = self.deferred.remove(&declared.id).unwrap_or_default();
            self.unreached.insert(
                declared.id,
                Unreached {
                    ctx,
                    declared,
                    deferred,
                },
            );
        }
        lowered.len()
    }

    /// Lowers the bodies of the subroutines a call through a hierarchy
    /// reached since their scope was lowered, following the calls in their
    /// automatic initializers and in their bodies, each in the scope it is
    /// declared in. Says whether any was lowered: a body lowered here can
    /// meet hierarchical names, which are resolved after.
    pub(super) fn lower_reached_later(&mut self) -> bool {
        let reached: Vec<SubroutineId> = self
            .unreached
            .keys()
            .copied()
            .filter(|id| self.called.contains(id))
            .collect();
        if reached.is_empty() {
            return false;
        }
        let mut lowered = Vec::new();
        for id in reached {
            let Some(Unreached {
                ctx,
                declared,
                deferred,
            }) = self.unreached.remove(&id)
            else {
                continue;
            };
            self.unit = self.hierarchy.scopes[ctx.plan_scope].file as u32;
            self.deferred.insert(id, deferred);
            self.lower_subroutine_body(ctx, declared);
            // The blocks of the body take their place among those of the
            // scope, as the bodies lowered with the scope do.
            self.assign_block_segments(ctx);
            lowered.push(id);
        }
        for id in lowered {
            for diagnostic in std::mem::take(self.deferred.entry(id).or_default()) {
                self.report(diagnostic);
            }
        }
        true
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
        let body_kind = match self.design().subroutine(id).kind {
            SubroutineKind::Task => Body::Task,
            SubroutineKind::Function { returns: None } => Body::Function { void: true },
            SubroutineKind::Function { returns: Some(_) } => Body::Function { void: false },
        };
        let inner = Ctx {
            scope: own,
            in_process: true,
            body: body_kind,
            function: Some(id),
            ..ctx
        };
        let statements: Vec<ast::Stmt> = node.children().filter_map(ast::Stmt::cast).collect();
        let enclosing = self
            .refusals
            .replace(body_rules::refusals(body_kind, statements.iter().cloned()));
        self.bodies.push(id);
        // Declared with the subroutine, for its header; a name the body
        // declares twice is reported here, with the body.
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
    fn callee(&self, ctx: Ctx, name: &str) -> Result<SubroutineId, String> {
        let key = identifier_key(name);
        let mut scope = Some(ctx.scope);
        while let Some(id) = scope {
            if let Some(NonValueName::Subroutine(subroutine)) = self
                .non_value_names
                .get(&id)
                .and_then(|names| names.get(key))
            {
                return Ok(*subroutine);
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
                    return Err(self.object_not_callable(object, name));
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
                    NonValueName::GenerateBlock(_) => {
                        format!("`{name}` names a generate block and cannot be called")
                    }
                    NonValueName::Instance(_) => {
                        format!("`{name}` names an instance and cannot be called")
                    }
                    NonValueName::LocalDefinition(_) => {
                        format!("`{name}` names a local definition and cannot be called")
                    }
                    NonValueName::Genvar(_) => {
                        format!("`{name}` names a genvar outside its generate loop and cannot be called")
                    }
                    NonValueName::Clocking(_) => {
                        format!("`{name}` names a clocking block and cannot be called")
                    }
                    NonValueName::Typedef { .. } => {
                        format!("`{name}` names a type and cannot be called")
                    }
                    NonValueName::Subroutine(_) => unreachable!(),
                };
                return Err(message);
            }
            scope = self.lexical_parent(id);
        }
        Err(format!("nothing declares `{name}`"))
    }

    /// Why a name that is an object cannot be called; `called` is how the
    /// call writes it.
    pub(super) fn object_not_callable(&self, object: ObjectId, called: &str) -> String {
        let object = self.design().object(object);
        match &object.kind {
            ObjKind::Net(_) => format!("`{called}` names a net and cannot be called"),
            ObjKind::Var => format!("`{called}` names a variable and cannot be called"),
            ObjKind::Param { local, .. } => format!(
                "`{called}` names a {} and cannot be called",
                if *local { "localparam" } else { "parameter" }
            ),
            ObjKind::Specparam { .. } => {
                format!("`{called}` names a specparam and cannot be called")
            }
            ObjKind::Event => format!("`{called}` names an event and cannot be called"),
        }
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
        site: CallSite,
        verilog_2005: bool,
    ) -> ExprId {
        let id = match self.callee(ctx, name) {
            Ok(id) => id,
            Err(message) => {
                if site == CallSite::VoidCast {
                    self.refused_calls.insert((loc.unit, loc.start));
                }
                self.error(Code::Undeclared, loc, message);
                return self.unread_expr(loc);
            }
        };
        self.called.insert(id);
        // A `with` clause of a call by name is refused before it is lowered.
        let call = HeldCall {
            ctx,
            actuals: self.actuals(ctx, list),
            with_clause: None,
            site,
            verilog_2005,
            body: ctx.body,
        };
        let called = self.design().subroutine(id).name.clone();
        let kind = self.checked_call(id, &called, call, loc);
        self.builder.add_expr(Expr { kind, loc })
    }

    /// The actuals of a call as it writes them, lowered in the scope of the
    /// call: each with its name when it has one, and `None` for the
    /// expression of an argument the call leaves out.
    fn actuals(&mut self, ctx: Ctx, list: Option<ast::ArgList>) -> Vec<Actual> {
        let Some(list) = list else {
            return Vec::new();
        };
        let mut actuals = Vec::new();
        for arg in list.args() {
            let at = self.loc(arg.syntax());
            // A named argument written `.b()` gives no expression: the
            // call leaves the argument out, as `,` does.
            let empty_named = arg.name().is_some()
                && matches!(
                    arg.expr(),
                    Some(ast::Expr::Node(ast::ExprKind::Paren(ref paren)))
                        if paren.inner().is_none()
                );
            if arg.is_empty() || empty_named {
                actuals.push(Actual {
                    argument: Some(arg),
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
                argument: Some(arg),
                expr,
                loc: at,
            });
        }
        // A comma that ends the list is an argument left out, as the
        // optional item of the list of arguments makes it; both
        // references read it so.
        if let Some(comma) = list.trailing_comma() {
            actuals.push(Actual {
                argument: None,
                expr: None,
                loc: self.token_loc(&comma),
            });
        }
        actuals
    }

    /// Lower the actuals in the caller's scope and retain its rules for binding.
    pub(super) fn held_call(
        &mut self,
        ctx: Ctx,
        call: Option<&ast::Call>,
        site: CallSite,
        verilog_2005: bool,
    ) -> HeldCall {
        HeldCall {
            ctx,
            actuals: self.actuals(ctx, call.and_then(ast::Call::args)),
            with_clause: call
                .and_then(|call| call.syntax().child_node(WITH_CLAUSE))
                .map(|clause| self.loc(&clause)),
            site,
            verilog_2005,
            body: ctx.body,
        }
    }

    /// Binds a call through a hierarchy to the task or the function `id`
    /// its path leads to (IEEE 1800-2017 §13.5, §23.6), as [`Self::user_call`]
    /// binds a call by name: `called` is the path the call writes, the
    /// checks are the ones of a call by name, and the expression `expr`,
    /// held for the path, becomes the call. The body of the callee is
    /// lowered by [`Self::lower_reached_later`].
    pub(super) fn bind_held_call(
        &mut self,
        id: SubroutineId,
        called: &str,
        held: HeldCall,
        expr: ExprId,
    ) {
        if let Some(clause) = held.with_clause {
            self.refuse_call(
                clause,
                format!("`{called}` does not accept a `with` clause"),
            );
            return;
        }
        let loc = self.design().expr(expr).loc;
        self.called.insert(id);
        let kind = self.checked_call(id, called, held, loc);
        self.builder.set_expr(expr, kind);
    }

    /// What a call of the task or the function `id` becomes once its actuals
    /// are lowered: the checks of a call (IEEE 1364-2005 §10.2.2, §10.3.3;
    /// IEEE 1800 §13.5.2), and the call with its arguments in the order the
    /// subroutine declares them. A task or a function declared `void`
    /// cannot be called in an expression. Read as Verilog-2005, a function
    /// cannot be called as a statement.
    fn checked_call(
        &mut self,
        id: SubroutineId,
        called: &str,
        call: HeldCall,
        loc: Loc,
    ) -> ExprKind {
        let HeldCall {
            ctx,
            actuals,
            with_clause: _,
            site,
            verilog_2005,
            body,
        } = call;
        let subroutine = self.design().subroutine(id);
        let (what, task, void) = match subroutine.kind {
            SubroutineKind::Task => ("task", true, false),
            SubroutineKind::Function { returns: None } => ("function declared `void`", false, true),
            SubroutineKind::Function { .. } => ("function", false, false),
        };
        let statement_function = site == CallSite::Statement && !task;
        if site == CallSite::VoidCast && task {
            self.refuse_call(
                loc,
                format!(
                    "`{called}` is a task, and a cast to `void` as a statement takes a call \
                     of a function (IEEE 1800 §13.4.1, A.6.10)"
                ),
            );
        }
        if site == CallSite::Value && (task || void) {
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
        let args = self
            .bind_arguments(ctx, id, called, &actuals, loc)
            .unwrap_or_else(|| {
                actuals
                    .iter()
                    .filter_map(|actual| actual.expr)
                    .collect::<Vec<_>>()
            });
        // Argument errors at the call take precedence over the caller's restriction.
        if site == CallSite::Statement && task && body.restricts_timing() {
            let context = match body {
                Body::Final => "a `final` procedure (IEEE 1800 §9.2.3, §13.4)",
                _ => "a function (IEEE 1800 §13.4)",
            };
            self.refuse_call(
                loc,
                format!("`{called}` is a task and cannot be called in {context}"),
            );
        }
        ExprKind::Call {
            callee: Callee::Function(id),
            args: args.into_boxed_slice(),
        }
    }

    /// The actuals of a call in the order of the formal arguments, or
    /// `None` when the call does not fit the subroutine and was reported.
    /// `called` is how the call writes the subroutine.
    fn bind_arguments(
        &mut self,
        ctx: Ctx,
        id: SubroutineId,
        called: &str,
        actuals: &[Actual],
        loc: Loc,
    ) -> Option<Vec<ExprId>> {
        let subroutine = self.design().subroutine(id);
        let task = subroutine.kind == SubroutineKind::Task;
        let name = called;
        let the = if task { "task" } else { "function" };
        let count = subroutine.arguments.len();
        let mut bound: Vec<Option<&Actual>> = vec![None; count];
        let mut valid = true;
        let mut named = false;
        for (position, actual) in actuals.iter().enumerate() {
            let index = match actual.name() {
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
            .filter(|actual| actual.name().is_none())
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
        // The arguments are read before the checks, which report.
        let arguments: Vec<Argument> = self.design().subroutine(id).arguments.clone();
        let mut ordered = Vec::with_capacity(count);
        for (argument, actual) in arguments.iter().zip(bound) {
            // An argument the call leaves out takes the default of its
            // declaration (IEEE 1800 §13.5.3), and is missing without one.
            let formal = &argument.name;
            let supplied = actual.and_then(|actual| actual.expr);
            let Some(expr) = supplied.or(argument.default) else {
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
            // An input actual is the source of an assignment to its
            // argument (IEEE 1800 §13.5.1), typed in the scope of the call
            // as the value of an assignment is. A default the call passes
            // was typed where it was declared. An argument whose type is
            // not elaborated, or whose array is not of a fixed size, says
            // nothing of its actual: the typing layer reads that type where
            // the call is resolved.
            let node = actual
                .filter(|_| supplied.is_some())
                .and_then(|actual| actual.argument.as_ref())
                .and_then(|arg| arg.expr())
                .and_then(|written| written.node().cloned());
            if argument.direction == Direction::Input {
                let target = self.object_type(argument.object);
                let unread = target == DataType::Error
                    || matches!(
                        &target,
                        DataType::Array(array) if !matches!(array.dims.first(), Some(ArrayDimension::Fixed(_)))
                    );
                if let (Some(node), false) = (&node, unread) {
                    self.check_value(ctx, node, expr, Some(&target), Code::Assignment);
                }
            }
            // The actual of an `output`, an `inout` or a `ref` argument is
            // checked as §13.5 gives it, the one the call writes and the
            // default the call passes alike: the compiler inserts the
            // default where the call leaves the argument out (§13.5.3).
            if !self.check_driven_actual(ctx, argument, expr, supplied.is_some(), the, name) {
                valid = false;
            } else if let (true, Some(node)) = (argument.direction != Direction::Input, &node) {
                // The actual stands as a destination, and an index in it is
                // a value, as the index of any destination is.
                self.check_value(ctx, node, expr, None, Code::Range);
            }
            ordered.push(expr);
        }
        valid.then_some(ordered)
    }

    /// Checks the actual of an argument of an `output`, an `inout` or a
    /// `ref` direction as IEEE 1800 §13.5 gives it, and returns whether it
    /// stands. `written` says whether the call writes the actual or passes
    /// the default of the declaration in its place, as it does when it
    /// leaves the argument out (§13.5.3); a default no call passes is not
    /// read. The actual of an output or an inout is an expression a
    /// procedural assignment can write (IEEE 1364-2005 §10.2.2; IEEE 1800
    /// §13.5.1): a name it cannot write is the assignment's error, and the
    /// only one of the actual. The actual of a `ref` is a variable (IEEE
    /// 1800 §13.5.2). `called` is how the call writes the subroutine.
    fn check_driven_actual(
        &mut self,
        ctx: Ctx,
        argument: &Argument,
        expr: ExprId,
        written: bool,
        the: &str,
        called: &str,
    ) -> bool {
        let takes = match argument.direction {
            Direction::Output => "an output argument",
            Direction::Inout => "an inout argument",
            Direction::Ref => "a `ref` argument",
            Direction::Input => return true,
        };
        let formal = &argument.name;
        // A default stands in the header of the subroutine, not at the call.
        let which = if written { "the actual" } else { "the default" };
        let of = format!("{which} of {takes} `{formal}` of the {the} `{called}`");
        match argument.direction {
            Direction::Output | Direction::Inout => {
                if !self.check_writable_target(expr) {
                    return false;
                }
                if self.is_lvalue(expr) {
                    // The operands are those of a concatenation that is
                    // assigned to (IEEE 1800 §11.4.12, §13.5.1).
                    self.check_concatenation_target(ctx, expr);
                    return true;
                }
                let clause = if written {
                    "IEEE 1364-2005 §10.2.2; IEEE 1800 §13.5.2"
                } else {
                    "IEEE 1800 §13.5.1, §13.5.3"
                };
                self.actual_error(
                    expr,
                    Code::Call,
                    format!("{of} shall be an lvalue ({clause})"),
                );
                false
            }
            Direction::Ref => {
                // The actual of a `ref` is a variable, or an element of an
                // unpacked array one; a select of bits of one is no whole object.
                let element = self.array_element(expr);
                if element.is_none() && !self.names_object(expr) {
                    let clause = if written {
                        "IEEE 1800 §13.5.2"
                    } else {
                        "IEEE 1800 §13.5.2, §13.5.3"
                    };
                    self.actual_error(
                        expr,
                        Code::Call,
                        format!("{of} shall be a variable ({clause})"),
                    );
                    return false;
                }
                if !self.const_ref_formals.contains(&argument.object) {
                    self.pass_by_ref(expr);
                }
                // The object of a hierarchical name is known later, the
                // element of an array named through one with it.
                let base = element.map_or(expr, |(base, _)| base);
                if self.is_name_reference(base) {
                    self.check_ref_object_later(ctx, expr, argument.object, of);
                    return true;
                }
                self.check_ref_object(expr, argument.object, &of)
            }
            Direction::Input => true,
        }
    }

    /// The object the actual of a `ref` argument names is a variable of a
    /// type equivalent to that of the argument (IEEE 1800 §13.5.2, §6.22.2):
    /// no parameter, specparam or net. An element of an unpacked array is
    /// one, of the type of the element. `of` names the actual. Says whether
    /// it stands.
    pub(super) fn check_ref_object(&mut self, expr: ExprId, formal: ObjectId, of: &str) -> bool {
        let Some(fault) = self.ref_object_fault(expr, formal) else {
            return true;
        };
        self.actual_error(expr, Code::Call, format!("{of} {fault}"));
        false
    }

    /// Why the actual of a `ref` argument does not stand, as the message
    /// goes on after what names the actual.
    fn ref_object_fault(&self, expr: ExprId, formal: ObjectId) -> Option<String> {
        let not_a_variable = || Some("shall be a variable (IEEE 1800 §13.5.2)".to_owned());
        // A select names a variable as an element of an unpacked array
        // alone, `a[1]`, `a[i]` or `m[1][2]`; a select of bits of a packed
        // value and a slice name no whole object.
        let (base, indices) = match self.design().expr(expr).kind {
            ExprKind::Select { .. } => match self.selects_of_name(expr) {
                Some(element) => element,
                None => return not_a_variable(),
            },
            _ => (expr, 0),
        };
        if let ExprKind::Ref(id) = self.design().expr(base).kind {
            let object = self.design().object(id);
            if !object.kind.is_variable() {
                return not_a_variable();
            }
            if self.const_ref_formals.contains(&id) && !self.const_ref_formals.contains(&formal) {
                return Some(format!(
                    "cannot be `{}`, a `const ref` argument (IEEE 1800 §13.5.2)",
                    object.name
                ));
            }
            if self.design().r#type(object.ty).is_error() {
                return None;
            }
        }
        // The type of a variable, or of what the binding of a clockvar
        // names. A name which failed to resolve has none, and has already
        // been diagnosed.
        let mut supplied = self.stored_type(base)?;
        for _ in 0..indices {
            supplied = match supplied {
                DataType::Array(array) => array.element_type(),
                DataType::Named(_) | DataType::Error => return None,
                _ => return not_a_variable(),
            };
        }
        let expected = self.design().r#type(self.design().object(formal).ty);
        let (required, supplied) = inequivalent_types(expected, &supplied)?;
        let name = self.design().expr_text(expr);
        Some(format!(
            "requires a type equivalent to `{required}`, and `{name}` has type `{supplied}` \
             (IEEE 1800 §13.5.2, §6.22.2)"
        ))
    }

    /// The base of an actual of a `ref` argument that names an element of
    /// an unpacked array, `a[1]`, `a[i]` or `m[1][2]`, and how many
    /// dimensions its indices select (IEEE 1800 §13.5.2): `None` for a name
    /// whole, for a slice, for a select of bits of a packed value and for
    /// a select of anything but a name. The base is a name, or a
    /// hierarchical name whose object is not known yet.
    fn array_element(&self, expr: ExprId) -> Option<(ExprId, usize)> {
        let (base, indices) = self.selects_of_name(expr)?;
        match &self.design().expr(base).kind {
            ExprKind::Ref(object) => {
                let ty = self.design().r#type(self.design().object(*object).ty);
                (ty.is_error() || indices <= ty.unpacked.len()).then_some((base, indices))
            }
            _ if self.is_name_reference(base) => Some((base, indices)),
            _ => None,
        }
    }

    /// A chain of bit selects, `a[1][2]`, and what it selects: the
    /// expression the first index is written after, and how many follow.
    fn selects_of_name(&self, expr: ExprId) -> Option<(ExprId, usize)> {
        let (base, indices) = self.trailing_indices(expr);
        (indices > 0).then_some((base, indices))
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
        let value = statement.value().map(|value| {
            let expr = self.lower_expr(ctx, &value);
            // The value a function returns is the source of an assignment
            // to its result (IEEE 1800 §13.4.1); a task returns none.
            let target = self
                .bodies
                .last()
                .and_then(|&id| self.function_result(id))
                .map(|result| self.object_type(result));
            self.check_value(ctx, &value, expr, target.as_ref(), Code::Assignment);
            expr
        });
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

/// The required and the supplied type to report where the object of a `ref`
/// argument is of no type equivalent to the argument's (IEEE 1800 §6.22.2),
/// and `None` where it is or where either type is not known.
fn inequivalent_types(expected: &Type, supplied: &DataType) -> Option<(String, String)> {
    if expected.is_error() {
        return None;
    }
    let Some(ty) = plan::elaborated_type(supplied) else {
        // A binding can have a type only the typing layer represents.
        return (!plan::data_type(expected).equivalent_element(supplied))
            .then(|| (expected.to_string(), supplied.to_string()));
    };
    if expected.equivalent(&ty) {
        return None;
    }
    let (required, shown) = (expected.to_string(), ty.to_string());
    // Types can differ only in what their short names leave out.
    Some(if required == shown {
        (detailed_type(expected), detailed_type(&ty))
    } else {
        (required, shown)
    })
}

/// A type named with its signedness and with each dimension as packed or
/// unpacked.
fn detailed_type(ty: &Type) -> String {
    let signing = if ty.signed { "signed" } else { "unsigned" };
    let mut text = format!("{signing} {}", ty.element.name());
    for dim in &ty.packed {
        text.push_str(&format!(" packed {dim}"));
    }
    for dim in &ty.unpacked {
        text.push_str(&format!(" unpacked {dim}"));
    }
    text
}
