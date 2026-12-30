//! Statements: from the syntax tree to the design's trees.
//!
//! A statement becomes a node over its expressions and the statements it
//! holds. A named block opens a scope (IEEE 1364-2005 §9.8.1), so a
//! `disable` finds it by name among the blocks that enclose it, and the
//! block or the task any other name leads to once the design is whole.

use iapyx_syntax::ast::{self, AstNode, Stmt as Written, StmtKind as WrittenKind};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode, SyntaxToken};
use iapyx_value::Vec4;

use super::expr::binary_op;
use super::hierarchical::{AwaitedVariable, DriveControl};
use super::plan;
use super::subroutine::CallSite;
use super::{Ctx, Elaborator};
use crate::body_rules::{Rule, Timing};
use crate::design::{
    AssertionKind, BinaryOp, Callee, CaseArm, CaseKind, Code, Const, Deferred, Delay, Diagnostic,
    Dim, Edge, Element, EventControl, Expr, ExprId, ExprKind, Join, Loc, LoopDimension,
    LoopVariable, ObjKind, Object, ProcdAssignKind, Qualifier, RandCaseArm, Scope, ScopeId,
    ScopeKind, Section, Sensitivity, Severity, Stmt, StmtId, StmtKind, SubroutineKind,
    TimingControl, Type,
};
use crate::typing::const_fn::{cast_of_no_call, void_operand, VOID_OF_NO_CALL};
use crate::typing::data_type::DataType;

impl Elaborator<'_> {
    /// Lowers a statement node to a statement of the design.
    pub(crate) fn lower_stmt(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtId {
        let loc = self.loc(node);
        // A null statement is a node of its own where a construct holds
        // it directly: `if (c) ;`.
        if node.kind() == NULL_STMT {
            return self.builder.add_stmt(Stmt {
                kind: StmtKind::Null,
                loc,
            });
        }
        if node.kind() != STMT {
            self.unsupported(Section::Statements, loc, "a statement");
            return self.unread_stmt(loc);
        }
        let written = ast::Stmt::from_syntax(node.clone());
        if let Some((block, label)) = written.block_scope() {
            return self.block(ctx, block, label, written.kind());
        }
        self.lower_statement_kind(ctx, written.kind(), loc)
    }

    fn lower_statement_kind(&mut self, ctx: Ctx, written: &WrittenKind, loc: Loc) -> StmtId {
        // A qualified `if` or `case` is at its qualifier keyword, not at the
        // label or attributes before it (IEEE 1800 §12.4.2, §12.5.3); the
        // labeled block keeps the position of the label.
        let loc = match written {
            WrittenKind::If(statement) if statement.qualifier().is_some() => {
                self.loc(statement.syntax())
            }
            WrittenKind::Case(statement) if statement.qualifier().is_some() => {
                self.loc(statement.syntax())
            }
            _ => loc,
        };
        // A function holds no timing control, and a task and a process do:
        // the rule is read before the statements are lowered, and reported
        // where the control stands as lowering meets its statement.
        if let Some(control) = timing_control(written) {
            self.refuse_timing(control);
        }
        let kind = match written {
            WrittenKind::If(statement) => self.if_stmt(ctx, statement.syntax()),
            WrittenKind::Case(statement) => self.case_stmt(ctx, statement.syntax()),
            WrittenKind::For(statement) => self.for_stmt(ctx, statement.syntax()),
            WrittenKind::While(statement) => StmtKind::While {
                cond: self.condition(ctx, statement.syntax()),
                body: self.body(ctx, statement.syntax()),
            },
            WrittenKind::DoWhile(statement) => self.do_while(ctx, statement.syntax()),
            WrittenKind::Foreach(statement) => return self.foreach_stmt(ctx, statement.syntax()),
            WrittenKind::Repeat(statement) => StmtKind::Repeat {
                count: self.condition(ctx, statement.syntax()),
                body: self.body(ctx, statement.syntax()),
            },
            WrittenKind::Forever(statement) => StmtKind::Forever {
                body: self.body(ctx, statement.syntax()),
            },
            WrittenKind::Delay(control, body) => StmtKind::Delay {
                delay: self.delay(ctx, control.syntax()),
                body: self.optional(ctx, body.as_deref()),
            },
            WrittenKind::Event(control, body) => StmtKind::Event {
                control: self.event_control(ctx, control.syntax()),
                body: self.optional(ctx, body.as_deref()),
            },
            WrittenKind::Wait(statement) => {
                if is_fork_wait(statement.syntax()) {
                    StmtKind::WaitFork
                } else {
                    StmtKind::Wait {
                        cond: self.condition(ctx, statement.syntax()),
                        body: Some(self.body(ctx, statement.syntax())),
                    }
                }
            }
            WrittenKind::Disable(statement) => {
                return self.disable(ctx, statement.syntax());
            }
            WrittenKind::Trigger(statement) => self.trigger(ctx, statement.syntax()),
            WrittenKind::Immediate(statement) => {
                return self.immediate_assertion(ctx, statement);
            }
            WrittenKind::Randcase(statement) => return self.randcase(ctx, statement),
            WrittenKind::WaitOrder(statement) => return self.wait_order(ctx, statement),
            WrittenKind::Cycle(control, body) => {
                // The default clocking block the delay waits for is known
                // once the whole body is lowered (IEEE 1800 §14.11).
                self.cycle_delays
                    .push((ctx.instance, self.loc(control.syntax())));
                StmtKind::CycleDelay {
                    count: self.cycle_count(ctx, control.syntax()),
                    body: self.optional(ctx, body.as_deref()),
                }
            }
            WrittenKind::ProcdAssign(statement) => self.procedural_assign(ctx, statement.syntax()),
            WrittenKind::Blocking(statement) => {
                return self.assignment(ctx, statement.syntax(), true);
            }
            WrittenKind::Nonblocking(statement) => {
                return self.assignment(ctx, statement.syntax(), false);
            }
            WrittenKind::IncDec(statement) => {
                return self.increment(ctx, statement.syntax());
            }
            WrittenKind::Break => self.jump(true, loc),
            WrittenKind::Continue => self.jump(false, loc),
            WrittenKind::Task(statement) => self.task(ctx, statement.syntax()),
            WrittenKind::Expr(statement) => self.expr_statement(ctx, statement, loc),
            WrittenKind::Return(statement) => self.return_stmt(ctx, statement.syntax()),
            WrittenKind::Null => StmtKind::Null,
            WrittenKind::Macro(_) => {
                self.unsupported(Section::Macros, loc, "a text macro left unexpanded");
                return self.unread_stmt(loc);
            }
            other => {
                let (section, what) = unread_statement(other);
                self.unsupported(section, loc, what);
                return self.unread_stmt(loc);
            }
        };
        self.builder.add_stmt(Stmt { kind, loc })
    }

    /// A `do` loop (IEEE 1800 §12.7.5): its statement, and the condition
    /// tested after each pass, so that the statement runs at least once.
    /// The statement is lowered first, as it is written first: the
    /// condition stands outside the statement, so a name a block of the
    /// statement declares is no name in it.
    fn do_while(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let statement = ast::DoWhileStmt::from_syntax(node.clone());
        let body = self.body(ctx, node);
        let cond = match statement.condition() {
            Some(condition) => self.lower_expr(ctx, &condition),
            None => self.unread_expr(self.loc(node)),
        };
        StmtKind::DoWhile { cond, body }
    }

    /// A `foreach` loop (IEEE 1800 §12.7.3): the array it names, the loop
    /// variables written between the brackets, each with the dimension of
    /// the array at its position, and the statement. The loop opens a
    /// scope without a name, as a `for` header that declares does, and each
    /// loop variable is an `int` of that scope: a name of the loop alone,
    /// which hides the name around it and is read-only in the statement.
    /// The array is read in the scope the loop stands in; an array named
    /// through a hierarchy, `u.a[j]` (A.6.8), names its object once every
    /// scope is declared, and the dimensions of its loop variables wait
    /// with it, read in the instance the path leads to.
    ///
    /// The dimensions are the unpacked dimensions of the array, then its
    /// packed dimensions, each iterated from its left bound to its right
    /// bound, read in each instance, and the characters of a string are one
    /// more dimension after them, which no declaration bounds. An empty
    /// slot skips its dimension. An array with no dimension is an error at
    /// its name, whatever the header names; a loop variable at a position
    /// past the dimensions of the array, and one with the name of the
    /// array, are errors where they stand.
    fn foreach_stmt(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtId {
        let statement = ast::ForeachStmt::from_syntax(node.clone());
        let loc = self.loc(node);
        let Some(path) = statement.array() else {
            self.unsupported(
                Section::SvStatements,
                loc,
                "a `foreach` that names no array",
            );
            return self.unread_stmt(loc);
        };
        let array_loc = self.loc(path.syntax());
        let array = self.lower_expr(ctx, path.syntax());
        // The dimensions of the array, when elaboration reads its type: an
        // array that was not read was reported where it stands. The
        // characters of a string are no dimension of a declaration: they
        // are one more dimension, after the declared ones (IEEE 1800
        // §20.7), which `characters` holds the position of. A name through
        // a hierarchy awaits its object.
        let mut characters = None;
        let mut awaited = false;
        let dimensions: Option<Vec<Dim>> = match self.design().expr(array).kind {
            ExprKind::Ref(object) => {
                let ty = self.design().r#type(self.design().object(object).ty);
                (!ty.is_error()).then(|| {
                    let dimensions = foreach_dimensions(ty);
                    characters = (ty.element == Element::String).then_some(dimensions.len());
                    dimensions
                })
            }
            ExprKind::Unsupported if self.is_reference(array) => {
                awaited = true;
                None
            }
            ExprKind::Unsupported => None,
            _ => {
                self.unsupported(
                    Section::SvStatements,
                    array_loc,
                    "a `foreach` over a select of an array",
                );
                None
            }
        };
        // How many dimensions the array has, the characters of a string
        // among them. The identifier designates an array, whatever the
        // header names: one with no dimension is an error where it stands,
        // and no loop variable of it is reported after that.
        let count = dimensions.as_ref().map_or(0, |dimensions| {
            dimensions.len() + usize::from(characters.is_some())
        });
        if dimensions.is_some() && count == 0 {
            self.error(
                Code::Loop,
                array_loc,
                foreach_no_dimension(path.syntax().text()),
            );
        }
        let unread = dimensions.is_none() && !awaited;
        let mut inner = ctx;
        self.open_block_scope(&mut inner, String::new(), node, loc);
        let int = self.scalar(Element::Int);
        let mut vars = Vec::new();
        // The loop variables whose dimension waits for the array.
        let mut waiting = Vec::new();
        for (index, slot) in statement.loop_variable_slots().into_iter().enumerate() {
            let Some(written) = slot else {
                vars.push(None);
                continue;
            };
            let name = node.text_at(written.text_range());
            let name_loc = self.loc(&written);
            // The two rules of a loop variable, read from the body before
            // it is lowered, in the order they are reported: a loop variable
            // with the name of the array declares nothing, and one named
            // twice is a name declared twice in the scope of the loop.
            let refused: Vec<Rule> = self
                .refused(name_loc)
                .iter()
                .map(|refusal| refusal.rule)
                .collect();
            if refused.contains(&Rule::LoopVariableOfArray) {
                self.error(
                    Code::Loop,
                    name_loc,
                    format!(
                        "`{name}` is a loop variable with the name of the array of its \
                         `foreach` (IEEE 1800 §12.7.3)"
                    ),
                );
                vars.push(None);
                continue;
            }
            let twice = refused.iter().find_map(|rule| match rule {
                Rule::LoopVariableTwice { first } => Some(*first),
                _ => None,
            });
            let var = match twice {
                Some(first) => {
                    self.duplicate_object(name, name_loc, self.range(first));
                    None
                }
                None => {
                    let var = self.declare(Object {
                        name: name.to_owned(),
                        scope: inner.scope,
                        kind: ObjKind::Var,
                        ty: int,
                        port: None,
                        implicit: false,
                        automatic: true,
                        net: None,
                        loc: name_loc,
                    });
                    if let Some(var) = var {
                        self.loop_variables.insert(var);
                    }
                    var
                }
            };
            let dim = match &dimensions {
                Some(dimensions) => {
                    let dim = dimensions.get(index).copied();
                    if characters == Some(index) {
                        Some(LoopDimension::Characters)
                    } else {
                        if dim.is_none() && count > 0 {
                            self.error(
                                Code::Loop,
                                name_loc,
                                foreach_past_dimensions(name, index, path.syntax().text(), count),
                            );
                        }
                        dim.map(LoopDimension::Bounds)
                    }
                }
                None if awaited => {
                    waiting.push(AwaitedVariable {
                        index,
                        var,
                        name: name.to_owned(),
                        loc: name_loc,
                    });
                    None
                }
                None => None,
            };
            vars.push(var.zip(dim).map(|(var, dim)| LoopVariable { var, dim }));
        }
        let body = self.body(inner, node);
        if unread {
            return self.unread_stmt(loc);
        }
        let id = self.builder.add_stmt(Stmt {
            kind: StmtKind::Foreach {
                array,
                vars: vars.into_boxed_slice(),
                body,
            },
            loc,
        });
        if awaited {
            self.check_foreach_later(
                ctx,
                id,
                array,
                array_loc,
                path.syntax().text().to_owned(),
                waiting,
            );
        }
        id
    }

    /// `break;` jumps out of the enclosing loop, and `continue;` jumps to
    /// the end of its statement and runs the control of the loop (IEEE 1800
    /// §12.8). Each can only be used in a loop, and neither can be used
    /// inside a fork-join block to control a loop outside the block; each is
    /// an error at the keyword where it stands so, and both references
    /// refuse a statement outside a loop. Which loop encloses the statement
    /// is read from the syntax of the process or of the body before its
    /// statements are lowered. The statement is held as it is written.
    fn jump(&mut self, r#break: bool, loc: Loc) -> StmtKind {
        let keyword = if r#break { "break" } else { "continue" };
        let rule = self
            .refused(loc)
            .iter()
            .map(|refusal| refusal.rule)
            .find(|rule| matches!(rule, Rule::Jump { .. } | Rule::JumpAcrossFork { .. }));
        match rule {
            Some(Rule::JumpAcrossFork { .. }) => self.error(
                Code::Jump,
                loc,
                format!(
                    "`{keyword}` cannot be used inside a fork-join block to control a loop \
                     outside the block (IEEE 1800 §12.8)"
                ),
            ),
            Some(Rule::Jump { .. }) => self.error(
                Code::Jump,
                loc,
                format!("`{keyword}` can only be used in a loop (IEEE 1800 §12.8)"),
            ),
            _ => {}
        }
        if r#break {
            StmtKind::Break
        } else {
            StmtKind::Continue
        }
    }

    /// A delay, an event control, a cycle delay, a `wait` or a
    /// `wait_order` that is a statement of the body of a function (IEEE
    /// 1364-2005 §10.3.1; IEEE 1800 §13.4): both references refuse each,
    /// and it is an error at the control where it stands. A task and a
    /// process may wait, and so may what a `fork ... join_none` block of a
    /// function holds (IEEE 1800 §13.4.4), where Icarus Verilog 13.0 refuses
    /// it and Verilator 5.054 reads it. The same rule applies to a cycle
    /// delay inside an assignment. A `final` procedure takes no cycle delay
    /// either (IEEE 1800 §9.2.3), as Verilator 5.054 refuses it.
    fn refuse_timing(&mut self, control: &SyntaxNode) {
        let loc = self.loc(control);
        if self
            .refused(loc)
            .iter()
            .any(|refusal| refusal.rule == Rule::CycleInFinal)
        {
            self.error(
                Code::Timing,
                loc,
                "a `final` procedure shall not contain a cycle delay (IEEE 1800 §9.2.3)".to_owned(),
            );
            return;
        }
        let Some(timing) = self
            .refused(loc)
            .iter()
            .find_map(|refusal| match refusal.rule {
                Rule::Timing(timing) | Rule::TimingWithinStatement(timing @ Timing::Cycle) => {
                    Some(timing)
                }
                _ => None,
            })
        else {
            return;
        };
        let what = match timing {
            Timing::Delay => "a delay control",
            Timing::Event => "an event control",
            Timing::Cycle => "a cycle delay",
            Timing::Wait => "a `wait` statement",
            Timing::WaitOrder => "a `wait_order` statement",
        };
        self.error(
            Code::Timing,
            loc,
            format!(
                "a function shall not contain {what} (IEEE 1364-2005 §10.3.1; IEEE 1800 \
                 §13.4)"
            ),
        );
    }

    /// A `fork ... join` or a `fork ... join_any` block that is a statement
    /// of the body of a function (IEEE 1800 §13.4): it holds the process
    /// that called the function until its branches end, as a delay control
    /// holds it, and it is an error at the block, each nested one included.
    /// What a `fork ... join_none` block of a function holds is read
    /// (§13.4.4). Verilator 5.054 refuses the block and Icarus Verilog 13.0
    /// reads it. The rule was not checked against IEEE 1364-2005: read as
    /// Verilog-2005 the block is read as it was, as Icarus Verilog reads it.
    fn refuse_joined_fork(&mut self, block: &SyntaxNode) {
        if !block.language().is_systemverilog() {
            return;
        }
        if self
            .refused(self.loc(block))
            .iter()
            .any(|refusal| refusal.rule == Rule::JoinedFork)
        {
            self.error(
                Code::Timing,
                self.loc(block),
                "a function shall not contain a `fork ... join` or a `fork ... join_any` block \
                 (IEEE 1800 §13.4)"
                    .to_owned(),
            );
        }
    }

    /// A statement elaboration could not read; the caller reports it.
    pub(crate) fn unread_stmt(&mut self, loc: Loc) -> StmtId {
        self.builder.add_stmt(Stmt {
            kind: StmtKind::Unsupported,
            loc,
        })
    }

    /// Block labels are visible throughout their declaring scope, including
    /// in statements preceding the labeled block.
    pub(super) fn declare_block_names(&mut self, scope: ScopeId, container: &SyntaxNode) {
        for label in super::plan::block_names(container) {
            if let Some(name) = label.first_token_text() {
                let loc = self.loc(&label);
                let block = super::NonValueName::Block(loc);
                let declaration = self
                    .non_value_names
                    .entry(scope)
                    .or_default()
                    .entry(super::plan::simple_name(name))
                    .or_insert(block);
                match *declaration {
                    super::NonValueName::Block(first) if first != loc => {
                        self.duplicate_object(name, loc, first)
                    }
                    _ => *declaration = block,
                }
            }
        }
    }

    fn open_block_scope(&mut self, ctx: &mut Ctx, name: String, node: &SyntaxNode, loc: Loc) {
        ctx.scope = self.builder.add_scope(Scope {
            kind: ScopeKind::Block,
            name,
            parent: Some(ctx.scope),
            instance: ctx.instance,
            objects: Vec::new(),
            loc,
        });
        self.declare_block_names(ctx.scope, node);
        self.procedural_blocks
            .entry((ctx.plan_scope, node.text_range()))
            .or_default()
            .scope = Some(ctx.scope);
    }

    /// An explicit block or the implicit block of a statement label. A named
    /// block opens a scope, and so does a block without a name that declares something:
    /// the declarations at its start declare in that scope, and a name of
    /// the block is not a name after it (IEEE 1364-2005 §9.8.1, §9.8.2).
    /// A block without a name that declares is of IEEE 1800; read as
    /// Verilog-2005 it is an error reported where the block is written, as
    /// Icarus Verilog reports it, and lowering only opens the scope
    /// ([`Self::refuse_verilog_2005_unnamed_block_declarations`]).
    fn block(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        label: Option<SyntaxNode>,
        body: &WrittenKind,
    ) -> StmtId {
        let loc = self.loc(node);
        let name = label.as_ref().and_then(SyntaxNode::first_token_text);
        let items: Vec<SyntaxNode> = node.child_nodes(BLOCK_ITEM).collect();
        let mut ctx = ctx;
        // A fork-join block that waits for its branches is refused in the
        // body of a function, read before the block is lowered.
        if let WrittenKind::Par(block) = body {
            self.refuse_joined_fork(node);
            ctx.in_function &= block.join_kind() != Some("join_none");
        }
        let id = self.builder.reserve_stmt();
        if let Some((label, name)) = label.as_ref().zip(name) {
            let name_loc = self.loc(label);
            // The label shares its parent's namespace, regardless of the
            // order in which hierarchy objects and processes are lowered. A
            // declaration the plan scope lowers to no design object, a
            // genvar or a generate block among them, is a name of that
            // scope alone: the label of a block declared in an inner scope,
            // a named block's or a subroutine body's, hides it (IEEE
            // 1800-2017 §23.9) and declares nothing twice.
            let in_plan_scope = self.plan_scopes.get(&ctx.scope) == Some(&ctx.plan_scope);
            let previous = self
                .design()
                .lookup(ctx.scope, name)
                .map(|object| self.design().object(object).loc)
                .or_else(|| {
                    in_plan_scope
                        .then(|| self.hierarchy.scopes[ctx.plan_scope].other_declaration(name))
                        .flatten()
                        .map(|node| self.loc(&node))
                });
            if let Some(previous) = previous {
                let (later, first) = if previous.start < name_loc.start {
                    (name_loc, previous)
                } else {
                    (previous, name_loc)
                };
                self.duplicate_object(name, later, first);
            }
            self.open_block_scope(&mut ctx, name.to_owned(), node, loc);
            self.blocks.push((name_loc, id));
            self.block_statements.insert(ctx.scope, id);
        } else if !items.is_empty() {
            self.open_block_scope(&mut ctx, String::new(), node, loc);
        }
        let mut entry = Vec::new();
        for item in &items {
            entry.extend(self.block_item(ctx, item));
        }
        let stmts = if matches!(body, WrittenKind::Seq(_) | WrittenKind::Par(_)) {
            self.branches(node)
                .into_iter()
                .map(|statement| self.lower_stmt(ctx, &statement))
                .collect()
        } else {
            vec![self.lower_statement_kind(ctx, body, loc)]
        };
        if name.is_some() {
            self.blocks.pop();
        }
        let name = name.map(str::to_owned);
        let kind = if let WrittenKind::Par(block) = body {
            let join = match block.join_kind() {
                Some("join_any") => Join::Any,
                Some("join_none") => Join::None,
                _ => Join::All,
            };
            StmtKind::Parallel {
                name,
                join,
                entry: entry.into_boxed_slice(),
                stmts: stmts.into_boxed_slice(),
            }
        } else {
            let mut all = entry;
            all.extend(stmts);
            StmtKind::Block {
                name,
                stmts: all.into_boxed_slice(),
            }
        };
        self.builder.set_stmt(id, Stmt { kind, loc });
        id
    }

    /// The declaration at the start of a block (IEEE 1364-2005 §9.8.1; IEEE
    /// 1800 §9.8.1). A variable, an event, a parameter and a localparam
    /// declare in the scope of the block; a typedef, an import and a `let`
    /// are reported where they stand. Returns the statement the declaration
    /// of an automatic variable puts at the entry of the block.
    fn block_item(&mut self, ctx: Ctx, item: &SyntaxNode) -> Option<StmtId> {
        let decl = item.child_after_attributes()?;
        let loc = self.loc(item);
        match decl.kind() {
            VAR_DECL => {
                let variable = ast::VarDecl::from_syntax(decl.clone());
                let automatic = match variable.lifetime() {
                    Some("automatic") => true,
                    Some("static") => false,
                    _ => self.automatic_scope(ctx),
                };
                self.declare_var(ctx, None, &decl, automatic);
                if automatic {
                    // Read as Verilog-2005 the assignment is an error
                    // already reported, and nothing of it is lowered.
                    let initializers: Vec<StmtId> = decl
                        .child_nodes(DECL_ITEM)
                        .filter(|_| decl.language().is_systemverilog())
                        .filter_map(|item| self.header_initializer(ctx, &item))
                        .collect();
                    return self.header_clause(initializers, Some(loc));
                }
                self.block_initializers(ctx, &decl);
            }
            EVENT_DECL => self.declare_event(ctx, None, &decl, self.automatic_scope(ctx)),
            PARAM_DECL => self.declare_block_parameters(ctx, &decl),
            TYPEDEF_DECL => {
                self.unsupported(Section::AggregateTypes, loc, "a typedef in a block");
            }
            IMPORT_DECL => {
                self.unsupported(Section::Packages, loc, "an import in a block");
            }
            LET_DECL => self.unsupported(Section::SvExpressions, loc, "a `let` in a block"),
            _ => self.unsupported(
                Section::LocalDeclarations,
                loc,
                "a declaration inside a block",
            ),
        }
        None
    }

    /// Whether the statements being lowered stand in a scope of `automatic`
    /// lifetime (IEEE 1800 §6.21): the body of an `automatic` task or
    /// function, declared so or in an `automatic` module, or else a module
    /// declared `automatic`. A variable a block declares in one inherits
    /// it, and a `static` task or function of an `automatic` module is
    /// static inside.
    fn automatic_scope(&self, ctx: Ctx) -> bool {
        if let Some(body) = self.bodies.last() {
            return self.design().subroutine(*body).automatic;
        }
        let def = self.design().instance(ctx.instance).def;
        self.modules[def.index()]
            .as_ref()
            .and_then(ast::ModuleDecl::header)
            .is_some_and(|header| {
                header
                    .syntax()
                    .children_with_tokens()
                    .any(|part| part.kind() == KW_automatic)
            })
    }

    /// What a static variable declaration of a block initializes. Its
    /// declaration assignment initializes it
    /// before the processes start, as one at the module level does
    /// (docs/specs/scheduling.md §S4). The assignment is of IEEE 1800: read
    /// as Verilog-2005 it is an error reported where it is written
    /// ([`Self::refuse_verilog_2005_initializers`]), and nothing of it is
    /// lowered.
    fn block_initializers(&mut self, ctx: Ctx, decl: &SyntaxNode) {
        if decl.language().is_systemverilog() {
            self.declaration_assignments(ctx, decl, true);
        }
    }

    /// An `if` statement (IEEE 1364-2005 §9.4). A `unique`, `unique0` or
    /// `priority` before it (IEEE 1800 §12.4.2) is held on the statement
    /// as its qualifier, and the statement is lowered as it is without
    /// one. A condition that is a constant the instance knows leaves one
    /// branch that cannot run; its statement is lowered in it
    /// ([`Self::lower_untaken`]), and either may run otherwise.
    fn if_stmt(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let statement = ast::IfStmt::from_syntax(node.clone());
        let qualifier = qualifier(statement.qualifier());
        let cond = self.condition(ctx, node);
        let taken = self.constant_condition(ctx, node);
        let branches = self.branches(node);
        let then = match branches.as_slice() {
            [branch, ..] if taken == Some(false) => self.lower_untaken(ctx, branch),
            [branch, ..] => self.lower_stmt(ctx, branch),
            [] => self.statement(ctx, node, 0),
        };
        let otherwise = match branches.get(1) {
            Some(branch) if taken == Some(true) => Some(self.lower_untaken(ctx, branch)),
            Some(branch) => Some(self.lower_stmt(ctx, branch)),
            None => None,
        };
        StmtKind::If {
            qualifier,
            cond,
            then,
            otherwise,
        }
    }

    /// Lowers the statement of the branch of an `if` that its condition
    /// leaves. The statement cannot run, so nothing it selects is read: the
    /// part selects in it whose bounds run against the declaration are read
    /// as Icarus Verilog 13.0 reads them, where a statement that can run
    /// still refuses them.
    fn lower_untaken(&mut self, ctx: Ctx, branch: &SyntaxNode) -> StmtId {
        self.untaken.push(branch.text_range());
        let lowered = self.lower_stmt(ctx, branch);
        self.untaken.pop();
        lowered
    }

    /// Which branch of the `if` statement `node` runs: the value of its
    /// condition where that is a constant the instance knows. `None` for a
    /// condition that reads a net or a variable or holds an unknown bit,
    /// where either branch may run. Nothing the reading reports is
    /// published: the condition is lowered as an expression of the process
    /// and reports what is wrong with it there.
    fn constant_condition(&self, ctx: Ctx, node: &SyntaxNode) -> Option<bool> {
        let condition = ast::exprs(node).next()?;
        let loc = self.loc(&condition);
        plan::expression_resolved(
            self.hierarchy,
            ctx.plan_scope,
            &condition,
            None,
            plan::Site {
                reference: Some(loc),
                in_specparam: true,
                declaration: &|name| self.procedural_declaration(ctx, name, loc),
            },
        )
        .value
        .truth()
    }

    /// A `case`, `casez` or `casex` statement (IEEE 1364-2005 §9.5). A
    /// `unique`, `unique0` or `priority` before it (IEEE 1800 §12.5.3) is
    /// held on the statement as its qualifier, and the statement is
    /// lowered as it is without one.
    fn case_stmt(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let statement = ast::CaseStmt::from_syntax(node.clone());
        let qualifier = qualifier(statement.qualifier());
        let loc = self.loc(node);
        let kind = match statement.keyword() {
            Some("casez") => CaseKind::CaseZ,
            Some("casex") => CaseKind::CaseX,
            _ => CaseKind::Case,
        };
        if statement.is_inside() || statement.is_matches() {
            self.unsupported(
                Section::SvStatements,
                loc,
                "a `case` statement of IEEE 1800",
            );
        }
        let selector = self.condition(ctx, node);
        let mut arms = Vec::new();
        let mut default = None;
        for arm in node
            .children()
            .filter(|child| matches!(child.kind(), CASE_ITEM | CASE_DEFAULT))
        {
            if arm.kind() == CASE_DEFAULT {
                default = default.or_else(|| {
                    self.branches(&arm)
                        .first()
                        .map(|statement| self.lower_stmt(ctx, statement))
                });
                continue;
            }
            let item = ast::CaseItem::from_syntax(arm.clone());
            let mut patterns = Vec::new();
            for pattern in item.patterns() {
                patterns.push(self.lower_expr(ctx, &pattern));
            }
            for range in arm.child_nodes(VALUE_RANGE) {
                let loc = self.loc(&range);
                self.unsupported(Section::SvExpressions, loc, "a value range pattern");
                patterns.push(self.unread_expr(loc));
            }
            if let Some(guard) = arm.child_node(PATTERN_GUARD) {
                self.unsupported(Section::SvExpressions, self.loc(&guard), "a pattern guard");
            }
            let body = self
                .branches(&arm)
                .first()
                .map(|statement| self.lower_stmt(ctx, statement));
            arms.push(CaseArm {
                patterns: patterns.into_boxed_slice(),
                body,
            });
        }
        StmtKind::Case {
            kind,
            qualifier,
            selector,
            arms: arms.into_boxed_slice(),
            default,
        }
    }

    /// A `for` statement: the assignments of its header, its condition and
    /// its body (IEEE 1364-2005 §9.6). A header that declares opens a scope
    /// for the loop, its declarations declare there, and each initializer is
    /// the blocking assignment it stands for, the first assignment of the
    /// loop (IEEE 1800 §12.7.1). Initializers and steps are lowered in
    /// order. An assignment of the initialization uses `=` alone: an
    /// increment, a decrement or an operator assignment there is an error
    /// at its operator and is not lowered. A step can call a function or,
    /// outside the body of a function, a task. Two or more statements in a
    /// clause form an unnamed block (IEEE 1800 Annex A.6.8). Read as
    /// Verilog-2005, which gives each clause one assignment, a second is an
    /// error at the comma before it. The loop's variables are not names
    /// after the loop.
    fn for_stmt(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let statement = ast::ForStmt::from_syntax(node.clone());
        let mut ctx = ctx;
        let mut cond = None;
        let mut inits = Vec::new();
        let mut steps = Vec::new();
        // Where the declarations of the header stand, for the block of
        // their initializers.
        let mut declared = None;
        if let Some(spec) = statement.spec() {
            let declarations: Vec<SyntaxNode> = spec.child_nodes(VAR_DECL).collect();
            if let Some(first) = declarations.first() {
                let loc = self.loc(first);
                declared = Some(loc);
                self.open_block_scope(&mut ctx, String::new(), node, loc);
                for decl in &declarations {
                    // Loop variables have automatic lifetime even in a static scope (§6.21).
                    self.declare_var(ctx, None, decl, true);
                }
                inits.extend(
                    declarations
                        .iter()
                        .flat_map(|decl| decl.child_nodes(DECL_ITEM))
                        .filter_map(|item| {
                            if ast::exprs(&item).next().is_none() {
                                self.error(
                                    Code::Syntax,
                                    self.loc(&item),
                                    "a variable declared in a `for` header requires an initializer (IEEE 1800 §12.7.1)"
                                        .to_owned(),
                                );
                                return None;
                            }
                            self.header_initializer(ctx, &item)
                        }),
                );
            }
            let mut clause = 0;
            for child in spec.children_with_tokens() {
                match child {
                    SyntaxElement::Token(token) if token.kind() == SEMI => clause += 1,
                    // The comma between two assignments of a clause.
                    SyntaxElement::Token(token)
                        if token.kind() == COMMA
                            && matches!(clause, 0 | 2)
                            && !node.language().is_systemverilog() =>
                    {
                        let which = if clause == 0 {
                            "initialization"
                        } else {
                            "step"
                        };
                        self.error(
                            Code::Syntax,
                            self.token_loc(&token),
                            format!(
                                "a second assignment in the {which} of a `for` header requires SystemVerilog"
                            ),
                        );
                    }
                    // Header declarations were handled above. For invalid
                    // initializers the parser has already reported the operator.
                    SyntaxElement::Node(child)
                        if clause == 0 && matches!(child.kind(), VAR_DECL | ERROR) => {}
                    SyntaxElement::Node(child) => {
                        if clause == 1 && cond.is_none() && ast::is_expr(&child) {
                            cond = Some(self.lower_expr(ctx, &child));
                        } else if child.kind() == BLOCKING_ASSIGN && matches!(clause, 0 | 2) {
                            let assignments = if clause == 0 { &mut inits } else { &mut steps };
                            assignments.push(self.assignment(ctx, &child, true));
                        } else if clause == 2 && matches!(child.kind(), CALL | MEMBER_EXPR) {
                            let call = if child.kind() == CALL {
                                self.call_statement(ctx, &child)
                            } else {
                                self.lower_expr(ctx, &child)
                            };
                            self.refuse_task_in_function(ctx, call);
                            steps.push(self.builder.add_stmt(Stmt {
                                kind: StmtKind::Call { call },
                                loc: self.loc(&child),
                            }));
                        } else {
                            let section = if clause == 0 {
                                Section::LocalDeclarations
                            } else {
                                Section::SvAssignments
                            };
                            self.unsupported(
                                section,
                                self.loc(&child),
                                "a clause of the `for` header",
                            );
                        }
                    }
                    SyntaxElement::Token(_) => {}
                }
            }
        }
        let body = self.body(ctx, node);
        StmtKind::For {
            init: self.header_clause(inits, declared),
            cond,
            step: self.header_clause(steps, None),
            body,
        }
    }

    /// A task of the design called in the body of a function, as a statement
    /// or in the step of a `for` header: a function calls no task, whether or
    /// not the task waits (IEEE 1800 §13.4), and it is an error at the call.
    /// What a `fork ... join_none` block of the function holds may call one
    /// (§13.4.4).
    fn refuse_task_in_function(&mut self, ctx: Ctx, call: ExprId) {
        let expr = self.design().expr(call);
        let ExprKind::Call {
            callee: Callee::Function(id),
            ..
        } = expr.kind
        else {
            return;
        };
        let loc = expr.loc;
        let subroutine = self.design().subroutine(id);
        if ctx.in_function && subroutine.kind == SubroutineKind::Task {
            let message = format!(
                "`{}` is a task and cannot be called in a function (IEEE 1800 §13.4)",
                subroutine.name
            );
            self.refuse_call(loc, message);
        }
    }

    /// What a clause of a `for` header that assigns lowers to: nothing, the
    /// one assignment, or a block without a name holding two or more in
    /// the order they are written (IEEE 1800 Annex A.6.8). The block stands
    /// where `declared` does, or, without one, where its first statement
    /// does.
    fn header_clause(&mut self, statements: Vec<StmtId>, declared: Option<Loc>) -> Option<StmtId> {
        match statements.len() {
            0 => None,
            1 => statements.into_iter().next(),
            _ => {
                let loc = declared.unwrap_or_else(|| self.design().stmt(statements[0]).loc);
                Some(self.builder.add_stmt(Stmt {
                    kind: StmtKind::Block {
                        name: None,
                        stmts: statements.into_boxed_slice(),
                    },
                    loc,
                }))
            }
        }
    }

    /// A `disable` statement (IEEE 1364-2005 clause 11; IEEE 1800-2017
    /// §9.6.2): the named block it disables, when that block encloses the
    /// statement; a task or a function by its name, `disable tk;`, a named
    /// block that does not enclose the statement, `disable b;`, and a block
    /// or a task named through a hierarchy, `disable u.b;`, which are held
    /// until every body is lowered and then take the block or the task they
    /// name as their target; `disable fork` ends every descendant process
    /// of the process that runs it (IEEE 1800 clause 9). A name that stands
    /// for a variable, or a genvar, is refused here.
    fn disable(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtId {
        let statement = ast::DisableStmt::from_syntax(node.clone());
        let loc = self.loc(node);
        if node
            .children_with_tokens()
            .any(|element| element.kind() == KW_fork)
        {
            return self.builder.add_stmt(Stmt {
                kind: StmtKind::DisableFork,
                loc,
            });
        }
        let Some(target) = statement.target() else {
            return self.unread_stmt(loc);
        };
        // A select after the last name, `disable b[0];`, is a syntax error
        // the parser reports: the name does not name the block without it.
        let last = target.syntax().children().last();
        if last.is_some_and(|part| part.kind() == SELECT) {
            return self.unread_stmt(loc);
        }
        let segments: Vec<String> = target.segments().collect();
        if segments.len() != 1 {
            // The statement is held as unread until its path is resolved.
            let stmt = self.builder.add_stmt(Stmt {
                kind: StmtKind::Disable {
                    name: String::new(),
                    target: None,
                },
                loc,
            });
            self.disable_through_hierarchy(ctx, target.syntax(), loc, stmt);
            return stmt;
        }
        let name = segments[0].clone();
        let (declaration, later) = self.visible_declaration(ctx, &name, loc);
        // A block the name declares is the target at once when it encloses
        // the statement.
        let enclosing = match declaration {
            Some(super::LexicalDeclaration::NonValue(super::NonValueName::Block(declared))) => self
                .blocks
                .iter()
                .rev()
                .find(|(block, _)| *block == declared)
                .map(|(_, id)| *id),
            _ => None,
        };
        let stmt = self.builder.add_stmt(Stmt {
            kind: StmtKind::Disable {
                name: name.clone(),
                target: enclosing,
            },
            loc,
        });
        // A variable the name stands for, one declared later in a scope
        // around included, and a genvar are no block or task.
        let variable = match declaration {
            Some(super::LexicalDeclaration::Object(id)) => Some(self.design().object(id).loc),
            None => later,
            Some(super::LexicalDeclaration::NonValue(super::NonValueName::Genvar)) => {
                self.error(
                    Code::Undeclared,
                    loc,
                    format!("`{name}` names a genvar and cannot be disabled"),
                );
                return stmt;
            }
            Some(_) => None,
        };
        if let Some(declared) = variable {
            self.report(
                crate::design::Diagnostic::error(
                    Code::Undeclared,
                    loc,
                    format!("`{name}` does not name a block or a task for `disable`"),
                )
                .with_note(declared, "declared here"),
            );
            return stmt;
        }
        if enclosing.is_some() {
            return stmt;
        }
        // A task or a function by its name, a named block that does not
        // enclose the statement and a name nothing declares wait for the
        // resolution after every body is lowered, as a `disable` through a
        // hierarchy does (IEEE 1800-2017 §9.6, §9.6.2, §23.6, §23.7.1): the
        // body of a task is lowered after every scope is, and a block is
        // found by the search a hierarchical name goes through, in a
        // process lowered later or in an instance around.
        self.disable_through_hierarchy(ctx, target.syntax(), loc, stmt);
        stmt
    }

    /// An event trigger, `-> event` (IEEE 1364-2005 §9.7.2) or `->> event`
    /// (IEEE 1800 §15.5.1): the event, and for `->>` the delay or event
    /// control written before it, `->> #2 ready;`, which is read as the
    /// timing control of an assignment is. The control is lowered before
    /// the event, as it is written first.
    fn trigger(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let statement = ast::EventTrigger::from_syntax(node.clone());
        let nonblocking = statement.is_nonblocking();
        let control = if nonblocking {
            self.timing_control(ctx, node)
        } else {
            None
        };
        let event = match statement.event() {
            Some(event) => {
                let expr = self.lower_expr(ctx, event.syntax());
                self.check_event_operand(
                    ctx,
                    EventOperand::Trigger { nonblocking },
                    event.syntax(),
                    expr,
                );
                expr
            }
            None => self.unread_expr(self.loc(node)),
        };
        StmtKind::Trigger {
            event,
            nonblocking,
            control,
        }
    }

    /// A `wait_order` (IEEE 1800 §15.5) is held on the statement as it is
    /// written, where it was reported as not elaborated yet: the named
    /// events it waits for, in the order they are written, and the
    /// statements of its action block, lowered in the scope the statement
    /// stands in, as the statements around them are. Each event is a named
    /// event, as the event of a trigger is: a net, a variable and a
    /// constant are errors at the event. The grammar gives one event or
    /// more (A.6.5), and the parser reports a list that names none; an
    /// event it could not read is held as an unread expression. Which
    /// events trigger, and whether each triggers in its turn, is for the
    /// kernel to decide as the design runs. A `wait_order` where an
    /// expression is read, `if (wait_order(a, b))`, is a syntax error of
    /// the parser.
    fn wait_order(&mut self, ctx: Ctx, written: &ast::WaitOrderStmt) -> StmtId {
        let node = written.syntax();
        let loc = self.loc(node);
        let mut events = Vec::new();
        for event in written.events() {
            let expr = self.lower_expr(ctx, event.syntax());
            self.check_event_operand(ctx, EventOperand::WaitOrder, event.syntax(), expr);
            events.push(expr);
        }
        let pass = written
            .action()
            .map(|statement| self.lower_stmt(ctx, statement.syntax()));
        let fail = written
            .else_action()
            .map(|statement| self.lower_stmt(ctx, statement.syntax()));
        self.builder.add_stmt(Stmt {
            kind: StmtKind::WaitOrder {
                events: events.into_boxed_slice(),
                pass,
                fail,
            },
            loc,
        })
    }

    /// The count of a cycle delay (IEEE 1800 §14.13): a number, a name or
    /// an expression in parentheses (A.6.2), lowered in the scope the
    /// statement stands in.
    fn cycle_count(&mut self, ctx: Ctx, control: &SyntaxNode) -> ExprId {
        let count = match ast::CycleDelay::from_syntax(control.clone()).count() {
            Some(ast::Expr::Node(count)) => Some(count.syntax().clone()),
            _ => ast::exprs(control).next(),
        };
        match count {
            Some(count) => self.lower_expr(ctx, &count),
            None => self.unread_expr(self.loc(control)),
        }
    }

    /// An immediate assertion (IEEE 1800 §16.4): `assert`, `assume` or
    /// `cover` of an expression, simple or deferred by `#0` or by `final`,
    /// is held on the statement, where each was reported as not elaborated
    /// yet. The expression and the statements of the action block are
    /// lowered as the statements around them are, in the scope the
    /// statement stands in; which statement runs, and when a deferred
    /// assertion is tested, is for the kernel to decide as the design runs.
    /// The `#0` of a deferred assertion is no timing control. A `cover` is
    /// not deferred (IEEE 1800 A.6.15): one written with `#0` or `final` is
    /// an error at the keyword, and the statement is held as written.
    /// `expect` (IEEE 1800 §16.17) is reported where it stands.
    fn immediate_assertion(&mut self, ctx: Ctx, written: &ast::ImmediateAssertion) -> StmtId {
        let node = written.syntax();
        let loc = self.loc(node);
        if node
            .children_with_tokens()
            .any(|element| element.kind() == KW_expect)
        {
            self.unsupported(Section::Assertions, loc, "an `expect` statement");
            return self.unread_stmt(loc);
        }
        let kind = match written.kind() {
            ast::AssertionKind::Assume => AssertionKind::Assume,
            ast::AssertionKind::Cover => AssertionKind::Cover,
            ast::AssertionKind::Assert => AssertionKind::Assert,
            ast::AssertionKind::Restrict => {
                self.unsupported(Section::Assertions, loc, "a `restrict` statement");
                return self.unread_stmt(loc);
            }
        };
        let deferred = if written.is_final() {
            Some(Deferred::Final)
        } else if written.is_deferred() {
            Some(Deferred::Zero)
        } else {
            None
        };
        // The expression is lowered before the statements, as it is
        // written first.
        let cond = match ast::exprs(node).next() {
            Some(expression) => self.lower_expr(ctx, &expression),
            None => self.unread_expr(loc),
        };
        // A `cover` holds its statement directly: no action block, and
        // no statement after an `else`.
        let (pass, fail) = match written.action() {
            Some(action) => (action.pass(), action.fail()),
            None => (written.body(), None),
        };
        let pass = pass.map(|statement| self.lower_stmt(ctx, statement.syntax()));
        let fail = fail.map(|statement| self.lower_stmt(ctx, statement.syntax()));
        if kind == AssertionKind::Cover && deferred.is_some() {
            self.error(
                Code::Assertion,
                loc,
                "`cover` is not deferred: only `assert` and `assume` take `#0` or `final` \
                 (IEEE 1800 §16.4.3, A.6.15)"
                    .to_owned(),
            );
        }
        self.builder.add_stmt(Stmt {
            kind: StmtKind::ImmediateAssertion {
                kind,
                deferred,
                cond,
                pass,
                fail,
            },
            loc,
        })
    }

    /// A `randcase` (IEEE 1800 §18.16) is held on the statement as it is
    /// written, where it was reported as not elaborated yet: each item with
    /// its weight and its statement, lowered in the scope the statement
    /// stands in, as the statements around them are, and a null statement
    /// as the null statement it is. A weight is a non-negative integral
    /// value, and one of another type is an error at the weight; a weight
    /// that is negative or unknown as the design runs is the kernel's. The
    /// grammar gives one item or more, each `weight : statement` (A.6.7):
    /// a statement with no item and an item written with `default` are
    /// errors at the keyword with the code `randomize`, as both references
    /// refuse each with a syntax error. The parser reads both, and an item
    /// written with `default` is held by no arm. Which item is taken, each
    /// weight being read at most once, and what a `randcase` does whose
    /// weights are all zero is for the kernel to decide as the design runs.
    fn randcase(&mut self, ctx: Ctx, written: &ast::RandcaseStmt) -> StmtId {
        let node = written.syntax();
        let loc = self.loc(node);
        let mut arms = Vec::new();
        let mut items = 0;
        for item in node
            .children()
            .filter(|child| matches!(child.kind(), CASE_ITEM | CASE_DEFAULT))
        {
            items += 1;
            if item.kind() == CASE_DEFAULT {
                self.error(
                    Code::Randomize,
                    self.loc(&item),
                    "a `randcase` takes no `default` item: each item is `weight : statement` \
                     (IEEE 1800 A.6.7, §18.16)"
                        .to_owned(),
                );
                continue;
            }
            // A string literal is a lone token, and is read too: it is a
            // weight of the wrong type, an error at it.
            let weight = match ast::all_exprs(item.clone()).next() {
                Some(ast::Expr::Node(weight)) => {
                    let weight = weight.syntax().clone();
                    let expr = self.lower_expr(ctx, &weight);
                    self.check_weight_operand(ctx, expr, &weight);
                    expr
                }
                Some(ast::Expr::Str(token)) => {
                    let expr = self.string_const(&token);
                    self.error(
                        Code::Randomize,
                        self.token_loc(&token),
                        "a weight of a `randcase` is an integral value, found `string`".to_owned(),
                    );
                    expr
                }
                _ => self.unread_expr(self.loc(&item)),
            };
            let body = self
                .branches(&item)
                .first()
                .map(|statement| self.lower_stmt(ctx, statement));
            arms.push(RandCaseArm { weight, body });
        }
        if items == 0 {
            self.error(
                Code::Randomize,
                loc,
                "a `randcase` names one item or more, each `weight : statement` (IEEE 1800 \
                 A.6.7, §18.16)"
                    .to_owned(),
            );
        }
        self.builder.add_stmt(Stmt {
            kind: StmtKind::RandCase {
                arms: arms.into_boxed_slice(),
            },
            loc,
        })
    }

    /// A weight of a `randcase` is an integral value (IEEE 1800 §18.16).
    /// A weight whose type is that of a hierarchical name is checked when
    /// its object is known. An operand whose type elaboration could not
    /// read keeps its diagnostic alone.
    fn check_weight_operand(&mut self, ctx: Ctx, expr: ExprId, operand: &SyntaxNode) {
        if self.awaits_type(expr) {
            self.check_weight_later(ctx, expr, operand);
            return;
        }
        let loc = self.loc(operand);
        if let Some(ty) = self.operand_type(ctx, operand, Code::Randomize) {
            self.check_weight_type(loc, &ty);
        }
    }

    pub(super) fn check_weight_type(&mut self, loc: Loc, ty: &DataType) {
        if *ty != DataType::Error && !ty.is_integral() {
            self.error(
                Code::Randomize,
                loc,
                format!("a weight of a `randcase` is an integral value, found `{ty}`"),
            );
        }
    }

    /// Only the storage written by a nonblocking assignment must outlive it.
    /// Index expressions, the RHS and the delay can read automatic variables.
    fn check_nonblocking_target_lifetime(&mut self, target: ExprId) {
        let mut pending = vec![target];
        while let Some(expr) = pending.pop() {
            let expr = self.design().expr(expr);
            match &expr.kind {
                ExprKind::Select { base, .. } => pending.push(*base),
                ExprKind::Concat(parts) => pending.extend(parts.iter().rev().copied()),
                _ => {
                    if let Some(error) = self.automatic_operand_error(
                        expr,
                        Code::Assignment,
                        "a nonblocking assignment",
                    ) {
                        self.report(error);
                    }
                }
            }
        }
    }

    /// Procedural continuous assignments and monitor tasks retain their
    /// operands (§6.21). Walk the bound expressions, including target
    /// indices and the actual arguments of calls through the hierarchy.
    pub(super) fn check_retained_operands(&mut self) {
        let design = self.design();
        let mut errors = Vec::new();
        for stmt in design.stmts() {
            let (code, what) = match &stmt.kind {
                StmtKind::ProceduralAssign { kind, .. } => (
                    Code::Assignment,
                    format!("a procedural `{}`", kind.keyword()),
                ),
                StmtKind::Call { call } => {
                    let ExprKind::Call {
                        callee: Callee::System(name),
                        ..
                    } = &design.expr(*call).kind
                    else {
                        continue;
                    };
                    let family = name.strip_suffix(['b', 'h', 'o']).unwrap_or(name);
                    if !matches!(family, "monitor" | "fmonitor") {
                        continue;
                    }
                    (Code::Call, format!("`${name}`"))
                }
                _ => continue,
            };
            for root in stmt.exprs() {
                errors.extend(
                    design
                        .walk_expr(root)
                        .filter_map(|expr| self.automatic_operand_error(expr, code, &what)),
                );
            }
        }
        for error in errors {
            self.report(error);
        }
    }

    fn automatic_operand_error(&self, expr: &Expr, code: Code, what: &str) -> Option<Diagnostic> {
        let ExprKind::Ref(id) = expr.kind else {
            return None;
        };
        let object = self.design().object(id);
        // Keep an existing diagnostic at this operand, e.g. a write to a
        // read-only foreach index, as the primary error.
        if !object.automatic || self.errors_at.contains(&(expr.loc.unit, expr.loc.start)) {
            return None;
        }
        let message = format!(
            "`{}` is an automatic variable, which {what} cannot use (IEEE 1800 §6.21)",
            object.name
        );
        Some(Diagnostic::error(code, expr.loc, message).with_note(object.loc, "declared here"))
    }

    /// `assign`, `deassign`, `force` or `release` in a process (IEEE
    /// 1364-2005 §6.3).
    fn procedural_assign(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let statement = ast::ProcdAssign::from_syntax(node.clone());
        let kind = match statement.keyword() {
            Some("deassign") => ProcdAssignKind::Deassign,
            Some("force") => ProcdAssignKind::Force,
            Some("release") => ProcdAssignKind::Release,
            _ => ProcdAssignKind::Assign,
        };
        let lhs = self.lvalue_of(ctx, node);
        let rhs = statement.value().map(|value| self.lower_expr(ctx, &value));
        StmtKind::ProceduralAssign { kind, lhs, rhs }
    }

    /// A blocking or a nonblocking assignment, with the timing control
    /// after its operator when it has one (IEEE 1364-2005 §6.2). An
    /// operator assignment `a op= b` stands for `a = a op b`, and an
    /// increment or a decrement in the header of a `for`, `i++` and `--i`,
    /// for `i = i + 1` and `i = i - 1` (IEEE 1800 §11.4.1).
    fn assignment(&mut self, ctx: Ctx, node: &SyntaxNode, blocking: bool) -> StmtId {
        let loc = self.loc(node);
        let value = if blocking {
            ast::BlockingAssign::from_syntax(node.clone()).value()
        } else {
            ast::NonblockingAssign::from_syntax(node.clone()).value()
        };
        let operator = assignment_operator(node);
        let Some(operator) = operator else {
            self.unsupported(Section::SvAssignments, loc, "an operator assignment");
            return self.unread_stmt(loc);
        };
        // Whether the assignment blocks, and the operator its right-hand
        // side applies to the left-hand side as it was.
        let (blocking, stands_for) = match (operator.kind(), blocking, value.is_some()) {
            (EQ, true, _) | (LE, false, _) => (blocking, None),
            (kind, true, true) if kind.compound_assignment_operator().is_some() => (
                true,
                kind.compound_assignment_operator().and_then(binary_op),
            ),
            (PLUS2, true, false) => (true, Some(BinaryOp::Add)),
            (DASH2, true, false) => (true, Some(BinaryOp::Sub)),
            _ => {
                self.unsupported(Section::SvAssignments, loc, "an operator assignment");
                return self.unread_stmt(loc);
            }
        };
        let lhs = self.lvalue_of(ctx, node);
        let rhs = match (stands_for, value) {
            (Some(op), value) => return self.stands_for(ctx, node, lhs, &operator, op, value),
            (None, Some(value)) => {
                let rhs = self.lower_expr(ctx, &value);
                self.check_assignment_type(ctx, lhs, &value, rhs);
                rhs
            }
            (None, None) => {
                self.unsupported(Section::Statements, loc, "an assignment without a value");
                self.unread_expr(loc)
            }
        };
        let control = self.timing_control(ctx, node);
        // A clockvar is written by a nonblocking assignment alone (IEEE
        // 1800 §14.16), and its drive takes a cycle delay alone: a cycle
        // delay inside any other assignment is an error at the `##`. A
        // name of the instance is none at once; a hierarchical name is
        // known once its path is resolved.
        if !blocking {
            let mut drive = control_node(node).map(|control| {
                if control.kind() == CYCLE_DELAY {
                    DriveControl::Cycle(self.loc(&control))
                } else {
                    DriveControl::Other(self.loc(&control))
                }
            });
            if let Some(DriveControl::Cycle(cycle)) = drive {
                let base = self.select_base(lhs);
                let problem = match self.design().expr(base).kind {
                    ExprKind::Concat(_) => Some(
                        "a drive with a cycle delay writes one signal of a clocking block, not \
                         a concatenation (IEEE 1800 §14.16)",
                    ),
                    ExprKind::Unsupported => None,
                    _ if self.is_reference(base) => None,
                    _ => Some(
                        "a cycle delay inside an assignment is of the drive of a signal of a \
                         clocking block alone, `cb.q <= ##2 y;` (IEEE 1800 §14.16)",
                    ),
                };
                if let Some(problem) = problem {
                    self.error(Code::Clocking, cycle, problem.to_owned());
                    // Each target still counts as a drive for direction checks.
                    drive = None;
                }
            }
            self.drive_reference(lhs, drive);
            self.check_nonblocking_target_lifetime(lhs);
        }
        let kind = StmtKind::Assign {
            blocking,
            lhs,
            rhs,
            control,
        };
        self.builder.add_stmt(Stmt { kind, loc })
    }

    /// `++lvalue;` or `lvalue--;`: the left-hand side takes its value plus
    /// or minus one, as `lvalue = lvalue + 1` and `lvalue = lvalue - 1` do
    /// (IEEE 1800 §11.4.1).
    fn increment(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtId {
        let loc = self.loc(node);
        let operator = node
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .find(|token| matches!(token.kind(), PLUS2 | DASH2));
        // A left-hand side the parser could not read has no token.
        let (Some(operator), Some(_)) = (
            operator,
            ast::IncDecStmt::from_syntax(node.clone())
                .lvalue()
                .filter(|lvalue| lvalue.syntax().first_token().is_some()),
        ) else {
            self.unsupported(
                Section::SvAssignments,
                loc,
                "an increment or a decrement without a left-hand side",
            );
            return self.unread_stmt(loc);
        };
        let op = if operator.kind() == PLUS2 {
            BinaryOp::Add
        } else {
            BinaryOp::Sub
        };
        let lhs = self.lvalue_of(ctx, node);
        self.stands_for(ctx, node, lhs, &operator, op, None)
    }

    /// The blocking assignment an operator assignment or an increment
    /// stands for (IEEE 1800 §11.4.1): the left-hand side `lhs` takes its
    /// own value with `op` applied to `value`, or to one when there is no
    /// value. The operation stands where the `operator` was written. Neither
    /// is of Verilog-2005, where the operator is an error.
    fn stands_for(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        lhs: ExprId,
        operator: &SyntaxToken,
        op: BinaryOp,
        value: Option<SyntaxNode>,
    ) -> StmtId {
        let loc = self.loc(node);
        if !node.language().is_systemverilog() {
            self.error(
                Code::Syntax,
                self.token_loc(operator),
                format!("`{}` requires SystemVerilog", operator.text()),
            );
            return self.unread_stmt(loc);
        }
        let current = self.lvalue_value(ctx, node);
        let rhs = match value {
            Some(value) => self.lower_expr(ctx, &value),
            None => self.one(operator),
        };
        let rhs = self.builder.add_expr(Expr {
            kind: ExprKind::Binary {
                op,
                lhs: current,
                rhs,
            },
            loc: self.token_loc(operator),
        });
        let kind = StmtKind::Assign {
            blocking: true,
            lhs,
            rhs,
            control: self.timing_control(ctx, node),
        };
        self.builder.add_stmt(Stmt { kind, loc })
    }

    /// The one an increment adds to the left-hand side or subtracts from
    /// it: the unsized literal `1`, standing where the operator was written.
    fn one(&mut self, operator: &SyntaxToken) -> ExprId {
        let loc = self.token_loc(operator);
        self.builder.add_expr(Expr {
            kind: ExprKind::Const(Const::Int {
                value: Vec4::from_u64(32, 1),
                signed: true,
            }),
            loc,
        })
    }

    /// A subroutine called as a statement (IEEE 1364-2005 §10.2.2;
    /// IEEE 1800 A.6.9): a system task by name, or the task or the
    /// function of the design a name declares, with or without its
    /// parentheses when it takes no arguments, `nop;`. A call through a
    /// hierarchy, `u.t(1, r);` or `u.t;`, is held until its path names the
    /// task or the function it calls, as a call in an expression is.
    fn task(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtKind {
        let loc = self.loc(node);
        let statement = ast::TaskEnable::from_syntax(node.clone());
        let verilog_2005 = !node.language().is_systemverilog();
        let call = match statement.call() {
            Some(call) => {
                let system = call.callee().is_some_and(|path| path.is_system());
                match system {
                    true => self.call_statement(ctx, call.syntax()),
                    false => {
                        let name = call
                            .callee()
                            .map(|path| path.segments().collect::<Vec<String>>().join("."))
                            .unwrap_or_default();
                        if through_scope(&name) {
                            return StmtKind::Call {
                                call: self.call_statement(ctx, call.syntax()),
                            };
                        }
                        self.user_call(
                            ctx,
                            &name,
                            call.args(),
                            loc,
                            CallSite::Statement,
                            verilog_2005,
                        )
                    }
                }
            }
            // Without parentheses the whole path is read, not its first name.
            None => match node
                .descendant(PATH_EXPR)
                .map(|path| {
                    let path = ast::PathExpr::from_syntax(path);
                    path.segments().collect::<Vec<String>>().join(".")
                })
                .filter(|name| !name.is_empty())
                .as_deref()
            {
                Some(name) if through_scope(name) => {
                    let path = node.descendant(PATH_EXPR).expect("the path of the name");
                    return StmtKind::Call {
                        call: self.scoped_call(ctx, &path, name, loc, CallSite::Statement),
                    };
                }
                Some(name) => match name.strip_prefix('$') {
                    Some(system) => self.system_call(ctx, system, Vec::new(), loc, true),
                    None => self.user_call(ctx, name, None, loc, CallSite::Statement, verilog_2005),
                },
                None => {
                    self.unsupported(Section::TasksFunctions, loc, "a call of a task");
                    return StmtKind::Unsupported;
                }
            },
        };
        self.refuse_task_in_function(ctx, call);
        StmtKind::Call { call }
    }

    /// A call statement written without its parentheses whose name reaches
    /// through a scope or the hierarchy, `u.t;`. One through `$unit` or a
    /// `::` scope is not read; one through a hierarchy is held as a call in
    /// an expression is.
    fn scoped_call(
        &mut self,
        ctx: Ctx,
        path: &SyntaxNode,
        name: &str,
        loc: Loc,
        site: CallSite,
    ) -> ExprId {
        if name.starts_with("$unit") || name.contains("::") {
            self.unsupported(
                Section::TasksFunctions,
                loc,
                &format!("a call of a task or a function through a scope, `{name}`"),
            );
            return self.unread_expr(loc);
        }
        let verilog_2005 = !path.language().is_systemverilog();
        self.call_through_hierarchy(ctx, path, None, loc, site, verilog_2005)
    }

    /// An expression written as a statement. The one held is a cast to
    /// `void` of a call of a function (IEEE 1800 §13.4.1, A.6.10), which
    /// is the call, its value done without: `void'(f(x));`, `void'(f);`
    /// and `void'($urandom);`.
    fn expr_statement(&mut self, ctx: Ctx, statement: &ast::ExprStmt, loc: Loc) -> StmtKind {
        if let Some(range) = cast_of_no_call(statement) {
            let loc = self.range(range);
            self.error(Code::Call, loc, VOID_OF_NO_CALL.to_owned());
            return StmtKind::Unsupported;
        }
        let Some(operand) = void_operand(statement) else {
            self.unsupported(Section::SvStatements, loc, "an expression statement");
            return StmtKind::Unsupported;
        };
        let call = match ast::expr_kind(operand.clone()) {
            Some(ast::ExprKind::Call(call)) => self.void_call(ctx, call.syntax()),
            Some(ast::ExprKind::Path(path)) => {
                let name = path.segments().collect::<Vec<String>>().join(".");
                let loc = self.loc(&operand);
                if through_scope(&name) {
                    self.scoped_call(ctx, &operand, &name, loc, CallSite::VoidCast)
                } else if let Some(system) = name.strip_prefix('$') {
                    self.system_call(ctx, system, Vec::new(), loc, false)
                } else {
                    self.user_call(ctx, &name, None, loc, CallSite::VoidCast, false)
                }
            }
            _ => {
                self.unsupported(Section::SvStatements, loc, "an expression statement");
                return StmtKind::Unsupported;
            }
        };
        StmtKind::Call { call }
    }

    // ---- parts of statements --------------------------------------------

    /// The single expression a statement is about: its condition, its
    /// count or its selector.
    fn condition(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        match ast::exprs(node).next() {
            Some(condition) => self.lower_expr(ctx, &condition),
            None => self.unread_expr(self.loc(node)),
        }
    }

    /// The statements a construct holds directly: its statements, and a
    /// null statement where it holds one.
    fn branches(&self, node: &SyntaxNode) -> Vec<SyntaxNode> {
        node.children()
            .filter(|child| matches!(child.kind(), STMT | NULL_STMT))
            .collect()
    }

    /// The statement a construct holds.
    fn body(&mut self, ctx: Ctx, node: &SyntaxNode) -> StmtId {
        self.statement(ctx, node, 0)
    }

    /// The `index`th statement a construct holds, or an unread statement
    /// when it holds none.
    fn statement(&mut self, ctx: Ctx, node: &SyntaxNode, index: usize) -> StmtId {
        match self.branches(node).into_iter().nth(index) {
            Some(statement) => self.lower_stmt(ctx, &statement),
            None => {
                let loc = self.loc(node);
                self.unsupported(Section::Statements, loc, "a statement without a body");
                self.unread_stmt(loc)
            }
        }
    }

    /// The statement after a timing control, when there is one.
    fn optional(&mut self, ctx: Ctx, statement: Option<&Written>) -> Option<StmtId> {
        statement.map(|statement| self.lower_stmt(ctx, statement.syntax()))
    }

    /// The expression on the left of an assignment.
    fn lvalue_node(&self, node: &SyntaxNode) -> Option<SyntaxNode> {
        node.child_node(LVALUE)
            .and_then(|lvalue| lvalue.children().next())
    }

    /// The left side of an assignment.
    fn lvalue_of(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        match self.lvalue_node(node) {
            Some(target) => self.assignment_target(ctx, &target, false),
            None => self.unread_expr(self.loc(node)),
        }
    }

    /// The left side of an assignment, read for its value.
    fn lvalue_value(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        match self.lvalue_node(node) {
            Some(target) => self.lvalue(ctx, &target, false),
            None => self.unread_expr(self.loc(node)),
        }
    }

    /// The delay or event control inside an assignment, after its
    /// operator, or the cycle delay the drive of a signal of a clocking
    /// block takes (IEEE 1800 §14.16), which counts cycles of the block of
    /// its clockvar and so needs no default clocking block.
    fn timing_control(&mut self, ctx: Ctx, node: &SyntaxNode) -> Option<TimingControl> {
        let control = control_node(node)?;
        match control.kind() {
            DELAY_CONTROL => Some(TimingControl::Delay(self.delay(ctx, &control))),
            EVENT_CONTROL => Some(TimingControl::Event(self.event_control(ctx, &control))),
            _ => {
                self.refuse_timing(&control);
                Some(TimingControl::Cycle(self.cycle_count(ctx, &control)))
            }
        }
    }

    /// A delay: one value, or the rise, fall and turn-off values, each an
    /// expression of any kind or a `min:typ:max` (Annex A A.2.2.3).
    pub(crate) fn delay(&mut self, ctx: Ctx, node: &SyntaxNode) -> Delay {
        let values: Vec<ExprId> = ast::exprs(node)
            .map(|value| self.lower_expr(ctx, &value))
            .collect();
        if values.is_empty() || values.len() > 3 {
            self.unsupported(Section::ContinuousAssign, self.loc(node), "a delay");
        }
        Delay {
            values: values.into_boxed_slice(),
        }
    }

    /// An event control: what it is sensitive to, or `@*`, which is
    /// sensitive to everything the statement reads (IEEE 1364-2005 §9.7).
    /// An item waits for the edge written before it, `posedge`, `negedge`
    /// or `edge`, and only while the condition written after it with `iff`
    /// is true (IEEE 1800 §9.4.2, §9.4.2.3).
    pub(crate) fn event_control(&mut self, ctx: Ctx, node: &SyntaxNode) -> EventControl {
        // The parser wraps the count and the actual @ control in an outer
        // EVENT_CONTROL for an intra-assignment repeat (IEEE 1364-2005 §9.7).
        if let Some(inner) = node.child_node(EVENT_CONTROL) {
            let count = self.condition(ctx, node);
            let mut control = self.event_control(ctx, &inner);
            control.repeat = Some(count);
            return control;
        }
        let implicit = ast::EventControl::from_syntax(node.clone()).is_implicit();
        if implicit {
            return EventControl {
                repeat: None,
                items: Box::from([]),
                implicit: true,
            };
        }
        let mut items = Vec::new();
        if let Some(event) = node.child_node(EVENT_EXPR).and_then(ast::EventExpr::cast) {
            for item in event.items() {
                let edge = match item.edge {
                    Some("posedge") => Some(Edge::Posedge),
                    Some("negedge") => Some(Edge::Negedge),
                    Some("edge") => Some(Edge::Both),
                    _ => None,
                };
                let loc = self.loc(&item.expr);
                let operand = item.expr.children().next();
                let name = operand.as_ref().and_then(super::expr::simple_name);
                let expr = match (edge, name) {
                    // `@(cb)` waits for the clocking event of the block
                    // (IEEE 1800 clause 14): the name is held for the
                    // resolution, as a name through a hierarchy is.
                    (None, Some(name)) if self.names_a_clocking_block(ctx, name, loc) => {
                        match item.expr.descendant(PATH_EXPR) {
                            Some(path) => self.dotted_name(ctx, &path, loc),
                            None => self.lower_expr(ctx, &item.expr),
                        }
                    }
                    _ => self.lower_expr(ctx, &item.expr),
                };
                // A name that leads to a clocking block, `@(u.cb)` too, is
                // the clocking event of the block once every scope is
                // lowered.
                self.event_item(expr, edge);
                if let Some(edge) = edge {
                    self.check_edge_operand(ctx, edge, &item.expr, expr);
                }
                let cond = item.cond.map(|cond| self.lower_expr(ctx, &cond));
                items.push(Sensitivity { edge, expr, cond });
            }
        }
        EventControl {
            repeat: None,
            items: items.into_boxed_slice(),
            implicit: false,
        }
    }

    /// Whether a bare name is declared as a clocking block in the scope.
    fn names_a_clocking_block(&self, ctx: Ctx, name: &str, loc: Loc) -> bool {
        matches!(
            self.visible_declaration(ctx, name, loc).0,
            Some(super::LexicalDeclaration::NonValue(
                super::NonValueName::Clocking(_)
            ))
        )
    }

    /// An edge detects a transition on the low bit of the expression's
    /// result (IEEE 1800 §6.12.1, §9.4.2).
    fn check_edge_operand(&mut self, ctx: Ctx, edge: Edge, operand: &SyntaxNode, expr: ExprId) {
        if self.awaits_type(expr) {
            self.check_edge_later(ctx, edge, expr, operand);
            return;
        }
        let loc = self.loc(operand);
        if let Some(ty) = self.operand_type(ctx, operand, Code::EventControl) {
            self.check_edge_type(edge, loc, &ty);
        }
    }

    /// The type of an expression a rule of the statements reads, from the
    /// typing layer in the scope of the expression. `None` where the
    /// reading reported what is wrong with the expression, a problem of a
    /// constant expression under `code`; lowering already reports a name
    /// nothing declares and a syntax the expression does not read.
    fn operand_type(&mut self, ctx: Ctx, operand: &SyntaxNode, code: Code) -> Option<DataType> {
        let loc = self.loc(operand);
        let site = plan::Site {
            reference: Some(loc),
            in_specparam: true,
            declaration: &|name| self.procedural_declaration(ctx, name, loc),
        };
        let lowered = self.lowered();
        match plan::expression_type_resolved(self.hierarchy, ctx.plan_scope, operand, site, lowered)
        {
            Ok(ty) => Some(ty),
            Err(problems) => {
                if self.diagnostics.iter().any(|d| {
                    d.severity == Severity::Error && d.loc.is_some_and(|at| loc.contains(at))
                }) {
                    return None;
                }
                for mut problem in problems {
                    if self.reads_reference_at(problem.loc) {
                        continue;
                    }
                    if problem.code == Code::Parameter {
                        problem.code = code;
                    }
                    self.hierarchy_diagnostic(&problem);
                }
                None
            }
        }
    }

    pub(super) fn check_edge_type(&mut self, edge: Edge, loc: Loc, ty: &DataType) {
        if *ty != DataType::Error && !ty.is_integral() {
            self.error(
                Code::EventControl,
                loc,
                format!(
                    "`{}` requires an integral expression, found `{ty}`",
                    edge.keyword()
                ),
            );
        }
    }

    /// An event trigger names a named event (IEEE 1364-2005 §9.7.2; IEEE
    /// 1800 §15.5.1), and so does each event of a `wait_order` (IEEE 1800
    /// §15.5). The type of the operand decides, not the kind of its
    /// declaration: a formal argument of a task declared `event` is a
    /// variable. An operand elaboration could not read, or whose type it
    /// could not, keeps its diagnostic alone.
    fn check_event_operand(
        &mut self,
        ctx: Ctx,
        operand_of: EventOperand,
        operand: &SyntaxNode,
        expr: ExprId,
    ) {
        if self.awaits_type(expr) {
            self.check_event_later(ctx, operand_of, expr, operand);
            return;
        }
        if let Some(ty) = self.stored_type(expr) {
            self.check_event_type(operand_of, self.loc(operand), &ty);
        }
    }

    pub(super) fn check_event_type(&mut self, operand_of: EventOperand, loc: Loc, ty: &DataType) {
        let keyword = operand_of.keyword();
        let message = match ty {
            DataType::Event | DataType::Error => return,
            DataType::Array(array) if array.base_element() == &DataType::Event => {
                format!("`{keyword}` requires a named event, and `{ty}` is an array of them")
            }
            ty => format!("`{keyword}` requires a named event, found `{ty}`"),
        };
        self.error(Code::EventControl, loc, message);
    }

    /// A delay or event control and the statement after it, as one
    /// statement: the body of an `always` that opens with a control.
    pub(crate) fn control_statement(
        &mut self,
        ctx: Ctx,
        control: &SyntaxNode,
        body: Option<StmtId>,
    ) -> StmtId {
        let loc = self.loc(control);
        let kind = match control.kind() {
            DELAY_CONTROL => StmtKind::Delay {
                delay: self.delay(ctx, control),
                body,
            },
            EVENT_CONTROL => StmtKind::Event {
                control: self.event_control(ctx, control),
                body,
            },
            _ => return self.unread_stmt(loc),
        };
        self.builder.add_stmt(Stmt { kind, loc })
    }
}

/// The error of an array of a `foreach` that has no dimension, whatever
/// its header names (IEEE 1800 §12.7.3).
pub(super) fn foreach_no_dimension(path: &str) -> String {
    format!(
        "`{path}` has no dimension: the array of a `foreach` is an identifier that designates \
         an array (IEEE 1800 §12.7.3)"
    )
}

/// The error of a loop variable of a `foreach` at the position `index`
/// of its header, past the `count` dimensions of its array (IEEE 1800
/// §12.7.3).
pub(super) fn foreach_past_dimensions(
    name: &str,
    index: usize,
    path: &str,
    count: usize,
) -> String {
    format!(
        "`{name}` is the loop variable of dimension {} and `{path}` has {}: a `foreach` names \
         no more loop variables than its array has dimensions (IEEE 1800 §12.7.3)",
        index + 1,
        match count {
            1 => "1 dimension".to_owned(),
            count => format!("{count} dimensions"),
        }
    )
}

/// The dimensions a `foreach` over a value of the type `ty` iterates,
/// outermost first: its unpacked dimensions, then its packed dimensions,
/// where an integer atom type has the implicit range of its width (IEEE
/// 1800 §6.3.2, §12.7.3). A scalar, a real and an event have none. A
/// string has none of these either: its characters are a dimension no
/// declaration bounds (§20.7), which the loop counts after these.
pub(super) fn foreach_dimensions(ty: &Type) -> Vec<Dim> {
    let mut dimensions = ty.unpacked.clone();
    dimensions.extend(ty.packed.iter().copied());
    if let Some(bits) = ty.element.bits().filter(|&bits| bits > 1) {
        dimensions.push(Dim::new(i64::from(bits) - 1, 0));
    }
    dimensions
}

/// The delay, the event control or the cycle delay written inside an
/// assignment, after its operator: where the timing control of the
/// assignment stands.
fn control_node(node: &SyntaxNode) -> Option<SyntaxNode> {
    node.children()
        .find(|child| matches!(child.kind(), DELAY_CONTROL | EVENT_CONTROL | CYCLE_DELAY))
}

/// The delay, the event control, the cycle delay, the `wait` or the
/// `wait_order` a statement is: where a timing control of the body stands.
fn timing_control(written: &WrittenKind) -> Option<&SyntaxNode> {
    match written {
        WrittenKind::Delay(control, _) => Some(control.syntax()),
        WrittenKind::Event(control, _) => Some(control.syntax()),
        WrittenKind::Cycle(control, _) => Some(control.syntax()),
        WrittenKind::Wait(statement) => Some(statement.syntax()),
        WrittenKind::WaitOrder(statement) => Some(statement.syntax()),
        _ => None,
    }
}

/// Whether a `wait` statement is `wait fork;` (IEEE 1800 clause 9): the
/// keyword `fork` stands directly after `wait`, with no condition and no
/// statement; a `fork` block as the body of a `wait (condition)` is not
/// one.
fn is_fork_wait(node: &SyntaxNode) -> bool {
    node.children_with_tokens()
        .any(|element| element.kind() == KW_fork)
}

/// A statement whose operand names a named event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EventOperand {
    /// An event trigger, `->` or `->>`.
    Trigger { nonblocking: bool },
    /// An event of a `wait_order`.
    WaitOrder,
}

impl EventOperand {
    /// The keyword the statement is written with.
    pub(super) fn keyword(self) -> &'static str {
        match self {
            EventOperand::Trigger { nonblocking } => {
                if nonblocking {
                    "->>"
                } else {
                    "->"
                }
            }
            EventOperand::WaitOrder => "wait_order",
        }
    }
}

/// The `unique`, `unique0` or `priority` written before an `if` or a
/// `case` (IEEE 1800 §12.4.2, §12.5.3), as the design holds it.
fn qualifier(written: Option<&str>) -> Option<Qualifier> {
    match written {
        Some("unique") => Some(Qualifier::Unique),
        Some("unique0") => Some(Qualifier::Unique0),
        Some("priority") => Some(Qualifier::Priority),
        _ => None,
    }
}

/// The section an unread statement belongs to, and how to name it.
fn unread_statement(kind: &WrittenKind) -> (Section, &'static str) {
    match kind {
        WrittenKind::Unclassified => (Section::Statements, "a statement with unrecognized syntax"),
        WrittenKind::ClockingBlock(_) => (Section::SvStatements, "a clocking block statement"),
        WrittenKind::Assertion(_) => (Section::Assertions, "a concurrent assertion"),
        WrittenKind::Randsequence(_) => (Section::SvStatements, "a `randsequence` statement"),
        _ => (Section::SvStatements, "a statement of IEEE 1800"),
    }
}

/// The operator of an assignment: the `++` or `--` a clause of a `for`
/// header may put before the left-hand side, else the token after it.
fn assignment_operator(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| !token.is_trivia())
        .filter(|token| matches!(token.kind(), PLUS2 | DASH2))
        .or_else(|| {
            let mut after_lvalue = false;
            node.children_with_tokens()
                .find_map(|element| match element {
                    SyntaxElement::Node(node) => {
                        after_lvalue |= node.kind() == LVALUE;
                        None
                    }
                    SyntaxElement::Token(token) => {
                        (after_lvalue && !token.is_trivia()).then(|| token.clone())
                    }
                })
        })
}

/// Whether a called name is qualified by a scope or reaches through the
/// hierarchy, so that no declaration of the calling scope gives it.
fn through_scope(path: &str) -> bool {
    path.starts_with("$unit") || path.starts_with("$root") || path.contains('.')
}
