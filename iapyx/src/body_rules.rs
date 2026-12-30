//! The rules of the statements of the body of a task or a function that
//! need neither a type nor a scope, decided once for elaboration and for
//! the constant-function reader (IEEE 1800 §12.8, §12.7.3, §13.4,
//! §13.4.1). Each reads the body its own way, and each held a copy of these
//! rules; the copies drifted, and the design refused in one reader what it
//! accepted in the other. The function below walks the statements and
//! returns what they refuse, as data: where a reader reports a refusal, and
//! in what words, stays in the reader. The statement of a process is read
//! the same way, for the rules of a jump and of `return`.
//!
//! What needs a type or a scope is not decided here: how many loop
//! variables an array has dimensions for, what a statement may write, and
//! what a constant function may not hold beyond these rules.

use std::collections::HashMap;

use iapyx_syntax::ast::{self, AstNode, StmtKind};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{CYCLE_DELAY, DELAY_CONTROL, EVENT_CONTROL};
use iapyx_syntax::{Diagnostic, SyntaxKind, SyntaxNode};

use crate::typing::scope::identifier_key;

/// The operand of a statement casting a function or method call to `void`
/// (IEEE 1800 A.6.10). Both readers check its syntax before resolving names.
pub(crate) fn void_operand(statement: &ast::ExprStmt) -> Result<Option<ast::ExprKind>, Diagnostic> {
    let Some(ast::Expr::Node(ast::ExprKind::Cast(cast))) = ast::first_expr(statement.syntax())
    else {
        return Ok(None);
    };
    if cast.type_text() != Some("void") {
        return Ok(None);
    }
    let Some(operand) = cast
        .expression()
        .and_then(ast::ParenExpr::cast)
        .and_then(|paren| paren.inner())
        .and_then(ast::expr_of)
    else {
        return Ok(None);
    };
    let range = operand.text_range();
    let no_call = || {
        Diagnostic::error(
            range,
            "a cast to `void` as a statement takes a call of a function or of a method",
        )
    };
    let ast::Expr::Node(kind) = operand else {
        return Err(no_call());
    };
    let path = match &kind {
        ast::ExprKind::Path(path) if path.trailing_select().is_none() => path.clone(),
        ast::ExprKind::Call(call) => call.callee().ok_or_else(no_call)?,
        ast::ExprKind::Member(_) => return Ok(Some(kind)),
        _ => return Err(no_call()),
    };
    let call = ast::Call::cast(kind.syntax().clone());
    check_call_syntax(&path, call.as_ref())?;
    if let Some(message) = path.name().and_then(system_task_in_expression) {
        return Err(Diagnostic::error(range, message));
    }
    Ok(Some(kind))
}

/// System tasks and timing checks cannot supply the value of an expression.
pub(crate) fn system_task_in_expression(identifier: &str) -> Option<String> {
    let name = identifier.strip_prefix('$')?;
    let kind = if crate::typing::system::is_system_task(name) {
        "system task"
    } else if crate::design::TimingCheckKind::from_name(identifier).is_some() {
        "system timing check"
    } else {
        return None;
    };
    Some(format!(
        "`{identifier}` is a {kind} and cannot be called in an expression"
    ))
}

/// Checks syntax that would be lost by lowering a call to a name and its
/// arguments (IEEE 1800 A.8.2). A qualified method can take a `with` clause.
pub(crate) fn check_call_syntax(
    path: &ast::PathExpr,
    call: Option<&ast::Call>,
) -> Result<(), Diagnostic> {
    let name = path.name().unwrap_or_default();
    if path.is_system() && !matches!(name, "$unit" | "$root") {
        return crate::typing::system::check_system_call_syntax(path, call, name);
    }
    if let Some(select) = path.trailing_select() {
        return Err(Diagnostic::error(
            select.text_range(),
            "a subroutine name cannot take a select",
        ));
    }
    if let Some(clause) = call.and_then(|call| call.syntax().child_node(SyntaxKind::WITH_CLAUSE)) {
        if path.segments().nth(1).is_none() && name != "randomize" {
            return Err(Diagnostic::error(
                clause.text_range(),
                format!("`{name}` does not accept a `with` clause"),
            ));
        }
    }
    Ok(())
}

/// What the statements belong to: what a `return` in them ends, and
/// whether they may wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Body {
    /// The statement of a process, where a `return` ends no subroutine.
    Process,
    /// The statement of a `final` procedure, a process that may not take a
    /// cycle delay (IEEE 1800 §9.2.3).
    Final,
    Task,
    /// A function, `void` when it is declared `void` (IEEE 1800 §13.4.1).
    Function {
        void: bool,
    },
}

/// What waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Timing {
    /// A delay control, `#`.
    Delay,
    /// An event control, `@`.
    Event,
    /// A cycle delay, `##`.
    Cycle,
    /// `wait`, and `wait fork`.
    Wait,
    /// `wait_order`.
    WaitOrder,
}

/// A rule of the body that a statement refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// `break` or `continue` with no loop around it (IEEE 1800 §12.8).
    Jump { keyword: &'static str },
    /// `break` or `continue` inside a fork-join block, with the loop it
    /// would control outside the block (IEEE 1800 §12.8).
    JumpAcrossFork { keyword: &'static str },
    /// `return` outside the body of a task or a function (IEEE 1800
    /// §12.8).
    ReturnOutsideBody,
    /// `return` inside a fork-join block of the body (IEEE 1800 §9.3.2).
    ReturnInFork,
    /// `return expression;` in a task or in a function declared `void`
    /// (IEEE 1800 §12.8, §13.4.1).
    ReturnsWithValue,
    /// `return;` in a function that returns a value (IEEE 1800 §13.4.1).
    ReturnsWithoutValue,
    /// A delay, an event control, a cycle delay, a `wait` or a
    /// `wait_order` that is a statement of a function (IEEE 1364-2005
    /// §10.3.1; IEEE 1800 §13.4), outside a `fork ... join_none` block,
    /// which may hold any statement a task may (IEEE 1800 §13.4.4).
    Timing(Timing),
    /// A delay, an event control or a cycle delay written inside an
    /// assignment or an event trigger of a function (IEEE 1800 §13.4),
    /// outside a `fork ... join_none` block (IEEE 1800 §13.4.4).
    TimingWithinStatement(Timing),
    /// A cycle delay of a `final` procedure, a statement or written inside
    /// an assignment, a `fork ... join_none` block of the procedure
    /// included (IEEE 1800 §9.2.3).
    CycleInFinal,
    /// A `fork ... join` or a `fork ... join_any` block that is a statement
    /// of a function (IEEE 1800 §13.4), outside a `fork ... join_none`
    /// block, which may hold any statement a task may (§13.4.4).
    JoinedFork,
    /// A loop variable of a `foreach` with the name of its array, or with
    /// a name of the path that leads to it (IEEE 1800 §12.7.3).
    LoopVariableOfArray,
    /// A loop variable of a `foreach` whose name an earlier one of the
    /// header has; `first` is where that one stands (IEEE 1800 §12.7.3).
    LoopVariableTwice { first: TextRange },
}

/// One rule a statement of the body refuses, and where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// The statement, or the `return`, the control or the loop variable
    /// in it, that refuses.
    pub at: TextRange,
    /// The rule refused.
    pub rule: Rule,
}

/// The refusals of one body, by where each stands.
#[derive(Debug, Default)]
pub(crate) struct Refusals {
    at: HashMap<TextRange, Vec<Refusal>>,
}

impl Refusals {
    /// The refusals that stand at `at`, in the order the body writes them.
    pub(crate) fn at(&self, at: TextRange) -> &[Refusal] {
        self.at.get(&at).map_or(&[], Vec::as_slice)
    }
}

/// The rules the statements `statements` refuse as the body `body`: the
/// statements of a task or a function, or the one statement of a process.
/// Every statement is read, in both arms of a branch and in the body of a
/// loop, whether or not a call runs it. A `randsequence` is a boundary: a
/// `break` and a `return` in one of its productions belong to it, not to
/// the loop or the subroutine around it, so its productions are not read.
pub(crate) fn refusals(body: Body, statements: impl Iterator<Item = ast::Stmt>) -> Refusals {
    let mut found = Vec::new();
    let mut reader = Reader {
        body,
        found: &mut found,
    };
    for statement in statements {
        reader.statement(&statement, Site::TOP);
    }
    let mut at = Refusals::default();
    for refusal in found {
        at.at.entry(refusal.at).or_default().push(refusal);
    }
    at
}

/// The loop variables of the header of a `foreach` that refuse a rule, in
/// the order of the header: `array` is the array the header names, and
/// `slots` its loop variables, `None` for an empty slot. A name is compared
/// by `identifier_key`, so an escaped identifier is the simple identifier
/// it spells (IEEE 1364-2005 §2.7.1). An array named through a hierarchy,
/// `u.a[i]`, has the identifier of its last name, `a` (IEEE 1800 §12.7.3,
/// A.6.8). A loop variable may not have a name before it either, `u`: it
/// would hide what the path starts at or goes through, and Verilator 5.054
/// refuses it.
pub(crate) fn loop_variables(
    array: Option<&ast::PathExpr>,
    slots: &[Option<SyntaxNode>],
) -> Vec<(SyntaxNode, Rule)> {
    let path: Vec<String> = array
        .into_iter()
        .flat_map(ast::PathExpr::segments)
        .collect();
    let mut seen: Vec<(TextRange, String)> = Vec::new();
    let mut refused = Vec::new();
    for variable in slots.iter().flatten() {
        let key = identifier_key(variable.text());
        if path.iter().any(|segment| identifier_key(segment) == key) {
            refused.push((variable.clone(), Rule::LoopVariableOfArray));
        }
        if let Some((first, _)) = seen.iter().rev().find(|(_, name)| name == key) {
            refused.push((variable.clone(), Rule::LoopVariableTwice { first: *first }));
        }
        seen.push((variable.text_range(), key.to_owned()));
    }
    refused
}

/// What encloses a statement.
#[derive(Clone, Copy)]
struct Site {
    /// A loop encloses it with no fork-join block between them.
    in_loop: bool,
    /// A loop encloses it, a fork-join block between them or none.
    in_any_loop: bool,
    /// A fork-join block encloses it.
    in_fork: bool,
    /// A `fork ... join_none` block encloses it, at any depth: what the
    /// block holds runs in a process of its own, and the subroutine
    /// returns without waiting for it (IEEE 1800 §13.4.4).
    in_background: bool,
}

impl Site {
    const TOP: Site = Site {
        in_loop: false,
        in_any_loop: false,
        in_fork: false,
        in_background: false,
    };

    /// The site of the statement of a loop.
    fn within_loop(self) -> Self {
        Self {
            in_loop: true,
            in_any_loop: true,
            ..self
        }
    }

    /// The site of a branch of the fork-join block `block`.
    fn within_fork(self, block: &ast::ParBlock) -> Self {
        Self {
            in_loop: false,
            in_fork: true,
            in_background: self.in_background || block.join_kind() == Some("join_none"),
            ..self
        }
    }
}

/// The walk over the statements of one body, recording what refuses a rule.
struct Reader<'a> {
    body: Body,
    found: &'a mut Vec<Refusal>,
}

impl Reader<'_> {
    fn refuse(&mut self, at: TextRange, rule: Rule) {
        self.found.push(Refusal { at, rule });
    }

    /// A control or a `wait` that waits, in the body of a function alone. A
    /// function returns without suspending the process that calls it (IEEE
    /// 1800 §13.4), and what a `fork ... join_none` block of it holds
    /// suspends the process of the block instead, so it may wait there
    /// (§13.4.4).
    fn timing(&mut self, at: TextRange, timing: Timing, rule: fn(Timing) -> Rule, site: Site) {
        if matches!(self.body, Body::Function { .. }) && !site.in_background {
            self.refuse(at, rule(timing));
        }
        if self.body == Body::Final && timing == Timing::Cycle {
            self.refuse(at, Rule::CycleInFinal);
        }
    }

    /// A control written inside an assignment or an event trigger.
    fn control_within(&mut self, statement: &SyntaxNode, site: Site) {
        let control = statement
            .children()
            .find(|child| matches!(child.kind(), DELAY_CONTROL | EVENT_CONTROL | CYCLE_DELAY));
        let Some(control) = control else {
            return;
        };
        let timing = match control.kind() {
            DELAY_CONTROL => Timing::Delay,
            EVENT_CONTROL => Timing::Event,
            _ => Timing::Cycle,
        };
        self.timing(
            control.text_range(),
            timing,
            Rule::TimingWithinStatement,
            site,
        );
    }

    fn optional(&mut self, statement: Option<&ast::Stmt>, site: Site) {
        if let Some(statement) = statement {
            self.statement(statement, site);
        }
    }

    /// The statements a node holds directly: an arm of a `case`, of a
    /// `randcase`, an action block or a clocking block.
    fn held(&mut self, node: &SyntaxNode, site: Site) {
        for statement in node.children().filter_map(ast::Stmt::cast) {
            self.statement(&statement, site);
        }
    }

    /// One statement, and the statements it holds.
    fn statement(&mut self, stmt: &ast::Stmt, site: Site) {
        let range = stmt.syntax().text_range();
        match stmt.kind() {
            StmtKind::Break => {
                if !site.in_loop {
                    self.jump("break", range, site);
                }
            }
            StmtKind::Continue => {
                if !site.in_loop {
                    self.jump("continue", range, site);
                }
            }
            StmtKind::Return(written) => {
                let at = written.syntax().text_range();
                match self.body {
                    Body::Process | Body::Final => {
                        self.refuse(at, Rule::ReturnOutsideBody);
                    }
                    body => {
                        if site.in_fork {
                            self.refuse(at, Rule::ReturnInFork);
                        }
                        match (body, written.value().is_some()) {
                            (Body::Task | Body::Function { void: true }, true) => {
                                self.refuse(at, Rule::ReturnsWithValue);
                            }
                            (Body::Function { void: false }, false) => {
                                self.refuse(at, Rule::ReturnsWithoutValue);
                            }
                            _ => {}
                        }
                    }
                }
            }
            StmtKind::Delay(control, inner) => {
                self.timing(
                    control.syntax().text_range(),
                    Timing::Delay,
                    Rule::Timing,
                    site,
                );
                self.optional(inner.as_deref(), site);
            }
            StmtKind::Event(control, inner) => {
                self.timing(
                    control.syntax().text_range(),
                    Timing::Event,
                    Rule::Timing,
                    site,
                );
                self.optional(inner.as_deref(), site);
            }
            StmtKind::Cycle(control, inner) => {
                self.timing(
                    control.syntax().text_range(),
                    Timing::Cycle,
                    Rule::Timing,
                    site,
                );
                self.optional(inner.as_deref(), site);
            }
            StmtKind::Wait(written) => {
                self.timing(
                    written.syntax().text_range(),
                    Timing::Wait,
                    Rule::Timing,
                    site,
                );
                self.optional(written.body().as_ref(), site);
            }
            StmtKind::WaitOrder(written) => {
                self.timing(
                    written.syntax().text_range(),
                    Timing::WaitOrder,
                    Rule::Timing,
                    site,
                );
                self.optional(written.action().as_ref(), site);
                self.optional(written.else_action().as_ref(), site);
            }
            StmtKind::Blocking(written) => self.control_within(written.syntax(), site),
            StmtKind::Nonblocking(written) => self.control_within(written.syntax(), site),
            StmtKind::Trigger(written) => self.control_within(written.syntax(), site),
            StmtKind::Foreach(written) => {
                for (variable, rule) in
                    loop_variables(written.array().as_ref(), &written.loop_variable_slots())
                {
                    self.refuse(variable.text_range(), rule);
                }
                self.optional(written.body().as_ref(), site.within_loop());
            }
            StmtKind::Seq(block) => {
                for statement in block.statements() {
                    self.statement(&statement, site);
                }
            }
            StmtKind::Par(block) => {
                let fork = site.within_fork(block);
                // The block holds the process that called the function
                // until its branches end, unless a `fork ... join_none`
                // block encloses it, whose branches run in a process of
                // their own (IEEE 1800 §13.4, §13.4.4).
                if matches!(self.body, Body::Function { .. }) && !fork.in_background {
                    self.refuse(block.syntax().text_range(), Rule::JoinedFork);
                }
                for statement in block.statements() {
                    self.statement(&statement, fork);
                }
            }
            StmtKind::If(written) => {
                self.optional(written.then_branch().as_ref(), site);
                self.optional(written.else_branch().as_ref(), site);
            }
            StmtKind::Case(written) => {
                for arm in written.arms() {
                    self.held(&arm, site);
                }
            }
            StmtKind::For(written) => self.optional(written.body().as_ref(), site.within_loop()),
            StmtKind::While(written) => self.optional(written.body().as_ref(), site.within_loop()),
            StmtKind::DoWhile(written) => {
                self.optional(written.body().as_ref(), site.within_loop())
            }
            StmtKind::Repeat(written) => self.optional(written.body().as_ref(), site.within_loop()),
            StmtKind::Forever(written) => {
                self.optional(written.body().as_ref(), site.within_loop())
            }
            StmtKind::Randcase(written) => {
                for item in written.items() {
                    self.held(item.syntax(), site);
                }
            }
            StmtKind::ClockingBlock(written) => self.held(written.syntax(), site),
            StmtKind::Assertion(written) => {
                if let Some(action) = written.action() {
                    self.held(action.syntax(), site);
                }
                self.optional(written.body().as_ref(), site);
            }
            StmtKind::Immediate(written) => {
                if let Some(action) = written.action() {
                    self.held(action.syntax(), site);
                }
                self.optional(written.body().as_ref(), site);
            }
            // A statement that holds no other, and a `randsequence`, whose
            // productions are a boundary.
            StmtKind::Null
            | StmtKind::Unclassified
            | StmtKind::Disable(_)
            | StmtKind::ProcdAssign(_)
            | StmtKind::Task(_)
            | StmtKind::Macro(_)
            | StmtKind::Expr(_)
            | StmtKind::IncDec(_)
            | StmtKind::Randsequence(_) => {}
        }
    }

    fn jump(&mut self, keyword: &'static str, at: TextRange, site: Site) {
        let rule = if site.in_any_loop {
            Rule::JumpAcrossFork { keyword }
        } else {
            Rule::Jump { keyword }
        };
        self.refuse(at, rule);
    }
}

#[cfg(test)]
mod tests {
    use iapyx_syntax::ast::{self, AstNode};
    use iapyx_syntax::text::TextRange;
    use iapyx_syntax::SyntaxKind::{FUNCTION_DECL, INITIAL, TASK_DECL};
    use iapyx_syntax::SyntaxNode;

    use super::{refusals, Body, Rule, Timing};

    type Refused = Vec<(String, Rule)>;

    /// What the statements of the body of the one task or function of
    /// `source` refuse, in the order of the body: the text that refuses,
    /// and the rule.
    fn body(source: &str, kind: Body) -> Refused {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let root = parsed.syntax();
        let decl = root
            .descendants()
            .find(|node| matches!(node.kind(), FUNCTION_DECL | TASK_DECL))
            .expect("the subroutine");
        read(&root, kind, decl.children().filter_map(ast::Stmt::cast))
    }

    /// What the statement of the one process of `source` refuses.
    fn process(source: &str) -> Refused {
        let parsed = iapyx_syntax::parse_systemverilog(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let root = parsed.syntax();
        let initial = root
            .descendants()
            .find(|node| node.kind() == INITIAL)
            .expect("the process");
        read(
            &root,
            Body::Process,
            initial.children().filter_map(ast::Stmt::cast),
        )
    }

    fn read(root: &SyntaxNode, kind: Body, statements: impl Iterator<Item = ast::Stmt>) -> Refused {
        let mut found: Vec<_> = refusals(kind, statements)
            .at
            .into_values()
            .flatten()
            .collect();
        found.sort_by_key(|refusal| refusal.at.start);
        found
            .into_iter()
            .map(|refusal| (root.text_at(refusal.at).to_owned(), refusal.rule))
            .collect()
    }

    const FUNCTION: Body = Body::Function { void: false };
    const VOID: Body = Body::Function { void: true };
    const TASK: Body = Body::Task;

    #[test]
    fn a_jump_is_refused_outside_a_loop_and_across_a_fork_join_block() {
        use Rule::{JoinedFork, Jump, JumpAcrossFork};
        // A `fork ... join` block of a function is refused itself (IEEE 1800
        // §13.4), so each case that holds one reports the block as well.
        let cases: [(&str, Refused); 12] = [
            ("break;", vec![("break;".into(), Jump { keyword: "break" })]),
            (
                "continue;",
                vec![(
                    "continue;".into(),
                    Jump {
                        keyword: "continue",
                    },
                )],
            ),
            ("for (int i = 0; i < 3; i++) break;", vec![]),
            ("while (n) begin begin if (n) continue; end end", vec![]),
            (
                "while (n) case (n) 1: break; default: return 1; endcase",
                vec![],
            ),
            (
                "do begin fork break; join end while (n);",
                vec![
                    ("fork break; join".into(), JoinedFork),
                    ("break;".into(), JumpAcrossFork { keyword: "break" }),
                ],
            ),
            (
                "fork for (int i = 0; i < 3; i++) break; join",
                vec![(
                    "fork for (int i = 0; i < 3; i++) break; join".into(),
                    JoinedFork,
                )],
            ),
            (
                "fork begin while (n) break; end join",
                vec![("fork begin while (n) break; end join".into(), JoinedFork)],
            ),
            (
                "fork break; join",
                vec![
                    ("fork break; join".into(), JoinedFork),
                    ("break;".into(), Jump { keyword: "break" }),
                ],
            ),
            (
                "while (n) begin fork break; join end",
                vec![
                    ("fork break; join".into(), JoinedFork),
                    ("break;".into(), JumpAcrossFork { keyword: "break" }),
                ],
            ),
            (
                "for (int i = 0; i < 3; i++) fork begin continue; end join_none",
                vec![(
                    "continue;".into(),
                    JumpAcrossFork {
                        keyword: "continue",
                    },
                )],
            ),
            (
                "foreach (a[i]) begin fork break; join end",
                vec![
                    ("fork break; join".into(), JoinedFork),
                    ("break;".into(), JumpAcrossFork { keyword: "break" }),
                ],
            ),
        ];
        for (statements, expected) in cases {
            let source = format!(
                "module top; int n; int a [2]; function int f(); {statements} endfunction endmodule"
            );
            assert_eq!(body(&source, FUNCTION), expected, "{statements}");
        }
    }

    #[test]
    fn a_return_is_refused_by_what_it_ends_and_by_its_value() {
        use Rule::{ReturnInFork, ReturnsWithValue, ReturnsWithoutValue};
        for (kind, statements, expected) in [
            (
                FUNCTION,
                "return;",
                vec![("return;".into(), ReturnsWithoutValue)],
            ),
            (FUNCTION, "return 1;", vec![]),
            (
                FUNCTION,
                "if (n) return; else return 1;",
                vec![("return;".into(), ReturnsWithoutValue)],
            ),
            (VOID, "return;", vec![]),
            (
                VOID,
                "return 1;",
                vec![("return 1;".into(), ReturnsWithValue)],
            ),
            (TASK, "return;", vec![]),
            (
                TASK,
                "return 1;",
                vec![("return 1;".into(), ReturnsWithValue)],
            ),
            (
                FUNCTION,
                "fork for (int i = 0; i < 3; i++) begin return; end join_none",
                vec![
                    ("return;".into(), ReturnInFork),
                    ("return;".into(), ReturnsWithoutValue),
                ],
            ),
            (
                TASK,
                "fork return 1; join_none",
                vec![
                    ("return 1;".into(), ReturnInFork),
                    ("return 1;".into(), ReturnsWithValue),
                ],
            ),
        ] {
            let source =
                format!("module top; int n; function int f(); {statements} endfunction endmodule");
            assert_eq!(body(&source, kind), expected, "{statements}");
        }
    }

    #[test]
    fn a_return_in_a_process_is_refused_as_ending_no_subroutine() {
        use Rule::{Jump, ReturnOutsideBody};
        for (statement, expected) in [
            ("return;", vec![("return;".into(), ReturnOutsideBody)]),
            (
                "begin fork return; join end",
                vec![("return;".into(), ReturnOutsideBody)],
            ),
            ("break;", vec![("break;".into(), Jump { keyword: "break" })]),
            ("#1 $finish;", vec![]),
        ] {
            let source = format!("module top; initial {statement} endmodule");
            assert_eq!(process(&source), expected, "{statement}");
        }
    }

    #[test]
    fn a_function_holds_no_timing_control_outside_join_none_and_a_task_holds_any() {
        use Rule::{JoinedFork, Timing as Waits, TimingWithinStatement};
        use Timing::{Delay, Event, Wait, WaitOrder};
        for (kind, statements, expected) in [
            (FUNCTION, "#1 n = 1;", vec![("#1".into(), Waits(Delay))]),
            (
                FUNCTION,
                "@(clk) n = 1;",
                vec![("@(clk)".into(), Waits(Event))],
            ),
            (
                FUNCTION,
                "wait (clk) n = 1;",
                vec![("wait (clk) n = 1;".into(), Waits(Wait))],
            ),
            (
                FUNCTION,
                "wait_order (clk, n) n = 1;",
                vec![("wait_order (clk, n) n = 1;".into(), Waits(WaitOrder))],
            ),
            (
                FUNCTION,
                "if (n) #1 n = 1;",
                vec![("#1".into(), Waits(Delay))],
            ),
            (
                FUNCTION,
                "n = #1 1;",
                vec![("#1".into(), TimingWithinStatement(Delay))],
            ),
            (
                FUNCTION,
                "n <= @(clk) 1;",
                vec![("@(clk)".into(), TimingWithinStatement(Event))],
            ),
            (FUNCTION, "n = 1;", vec![]),
            (VOID, "#1 n = 1;", vec![("#1".into(), Waits(Delay))]),
            // What a `fork ... join_none` block of a function holds may wait
            // (IEEE 1800 §13.4.4), a `fork ... join` inside it too; the other
            // two joins, and what follows the block, may not, and a block
            // that ends with one of them is refused itself (§13.4).
            (FUNCTION, "fork forever @(clk) n = 1; join_none", vec![]),
            (
                FUNCTION,
                "fork begin #1 n = 1; wait (clk); end join_none",
                vec![],
            ),
            (FUNCTION, "fork n = #1 1; join_none", vec![]),
            (FUNCTION, "fork fork #1 n = 1; join join_none", vec![]),
            (VOID, "fork wait_order (clk, n) n = 1; join_none", vec![]),
            (
                FUNCTION,
                "fork #1 n = 1; join",
                vec![
                    ("fork #1 n = 1; join".into(), JoinedFork),
                    ("#1".into(), Waits(Delay)),
                ],
            ),
            (
                FUNCTION,
                "fork #1 n = 1; join_any",
                vec![
                    ("fork #1 n = 1; join_any".into(), JoinedFork),
                    ("#1".into(), Waits(Delay)),
                ],
            ),
            (
                FUNCTION,
                "fork begin fork #1 n = 1; join_none @(clk) n = 2; end join",
                vec![
                    (
                        "fork begin fork #1 n = 1; join_none @(clk) n = 2; end join".into(),
                        JoinedFork,
                    ),
                    ("@(clk)".into(), Waits(Event)),
                ],
            ),
            (
                FUNCTION,
                "fork #1 n = 1; join_none #2 n = 2;",
                vec![("#2".into(), Waits(Delay))],
            ),
            (TASK, "#1 n = 1;", vec![]),
            (TASK, "wait (clk) n = 1;", vec![]),
        ] {
            let source = format!(
                "module top; logic clk; int n; function int f(); int n; {statements} endfunction \
                 endmodule"
            );
            assert_eq!(body(&source, kind), expected, "{statements}");
        }
    }

    #[test]
    fn a_function_holds_no_fork_join_block_outside_join_none_and_a_task_holds_any() {
        use Rule::JoinedFork;
        for (kind, statements, expected) in [
            (
                FUNCTION,
                "fork n = 1; join",
                vec![("fork n = 1; join".into(), JoinedFork)],
            ),
            (
                FUNCTION,
                "fork n = 1; join_any",
                vec![("fork n = 1; join_any".into(), JoinedFork)],
            ),
            (
                FUNCTION,
                "fork join",
                vec![("fork join".into(), JoinedFork)],
            ),
            (
                FUNCTION,
                "if (n) fork n = 1; join",
                vec![("fork n = 1; join".into(), JoinedFork)],
            ),
            (
                FUNCTION,
                "for (int i = 0; i < 2; i++) fork n = 1; join_any",
                vec![("fork n = 1; join_any".into(), JoinedFork)],
            ),
            (
                FUNCTION,
                "b : fork n = 1; join : b",
                vec![("fork n = 1; join : b".into(), JoinedFork)],
            ),
            (
                VOID,
                "fork n = 1; join",
                vec![("fork n = 1; join".into(), JoinedFork)],
            ),
            // What a `fork ... join_none` block holds runs in a process of
            // its own (IEEE 1800 §13.4.4): a `fork ... join` block inside it
            // is read, and the control in one too. The block that encloses
            // it is refused where it stands, and so is each of two nested
            // ones.
            (
                FUNCTION,
                "fork begin fork n = 1; join fork n = 2; join_any end join_none",
                vec![],
            ),
            (FUNCTION, "fork fork n = 1; join join_none", vec![]),
            (FUNCTION, "fork n = 1; join_none", vec![]),
            (
                FUNCTION,
                "fork fork #1 n = 1; join_none join",
                vec![("fork fork #1 n = 1; join_none join".into(), JoinedFork)],
            ),
            (
                FUNCTION,
                "fork fork n = 1; join n = 2; join",
                vec![
                    ("fork fork n = 1; join n = 2; join".into(), JoinedFork),
                    ("fork n = 1; join".into(), JoinedFork),
                ],
            ),
            (TASK, "fork n = 1; join", vec![]),
            (TASK, "fork n = 1; join_any", vec![]),
        ] {
            let source = format!(
                "module top; int n; function int f(); int n; {statements} endfunction endmodule"
            );
            assert_eq!(body(&source, kind), expected, "{statements}");
        }
        let in_a_process = "module top; int n; initial fork n = 1; join endmodule";
        assert!(process(in_a_process).is_empty(), "{in_a_process}");
    }

    #[test]
    fn a_loop_variable_is_refused_with_the_name_of_its_array_or_named_twice() {
        use Rule::{LoopVariableOfArray, LoopVariableTwice};
        for (header, expected) in [
            ("a[i]", vec![]),
            ("a[, j]", vec![]),
            ("a[\\i ]", vec![]),
            ("a[a]", vec![("a".into(), LoopVariableOfArray)]),
            ("u.a[a]", vec![("a".into(), LoopVariableOfArray)]),
            ("u.a[j, u]", vec![("u".into(), LoopVariableOfArray)]),
            ("t.u.a[u]", vec![("u".into(), LoopVariableOfArray)]),
            ("a[i, a]", vec![("a".into(), LoopVariableOfArray)]),
            (
                "a[i, i]",
                vec![(
                    "i".into(),
                    LoopVariableTwice {
                        first: loop_variable(1),
                    },
                )],
            ),
            (
                "a[\\i , i]",
                vec![(
                    "i".into(),
                    LoopVariableTwice {
                        first: loop_variable(2),
                    },
                )],
            ),
            (
                "a[a, a]",
                vec![
                    ("a".into(), LoopVariableOfArray),
                    ("a".into(), LoopVariableOfArray),
                    (
                        "a".into(),
                        LoopVariableTwice {
                            first: loop_variable(1),
                        },
                    ),
                ],
            ),
        ] {
            let source = format!(
                "module top; int a [2][2]; function int f(); foreach ({header}) n = n + 1; \
                 endfunction endmodule"
            );
            assert_eq!(body(&source, FUNCTION), expected, "{header}");
        }
    }

    /// Where the first loop variable of the header of the source above
    /// stands, `len` characters long.
    fn loop_variable(len: usize) -> TextRange {
        TextRange::at(
            "module top; int a [2][2]; function int f(); foreach (a[".len(),
            len,
        )
    }

    #[test]
    fn the_productions_of_a_randsequence_are_a_boundary() {
        let inside = "module top; function int f(); randsequence (top) top: { break; }; \
                      endsequence endfunction endmodule";
        assert!(body(inside, FUNCTION).is_empty(), "{inside}");
        let around =
            "module top; function int f(); for (int i = 0; i < 2; i++) randsequence (top) \
                      top: { x = x + 1; }; endsequence endfunction endmodule";
        assert!(body(around, FUNCTION).is_empty(), "{around}");
    }
}
