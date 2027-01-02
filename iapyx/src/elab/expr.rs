//! Expressions: from the syntax tree to the design's trees.
//!
//! A literal becomes its value, a name becomes the object it resolves to,
//! and an operator becomes a node over its operands. A form elaboration
//! does not read becomes an unread expression, reported where it stands.

use iapyx_syntax::ast::{self, AstNode, Expr as Written};
use iapyx_syntax::SyntaxElement::{Node, Token};
use iapyx_syntax::SyntaxKind::{self, *};
use iapyx_syntax::{SyntaxNode, SyntaxToken};
use iapyx_value::{Bit, Sign, Vec4};

use super::hierarchical::{Braces, Check, HierarchicalNames, Retype, Typed};
use super::subroutine::CallSite;
use super::{plan, Ctx, Elaborator, ImplicitNets};
use crate::design::{
    BinaryOp, Callee, CastForm, CastTarget, Code, Const, Diagnostic, Element, Expr, ExprId,
    ExprKind, Loc, ObjKind, ObjectId, Section, Select, Severity, SubroutineId, SubroutineKind,
    TimeUnit, TimingCheckKind, UnaryOp, VectorKind,
};
use crate::typing::data_type::{ArrayDimension, DataType, Range};
use crate::typing::literal::{self, LiteralError, MAX_WIDTH};
use crate::typing::system::{
    dynamic_bit_stream_operand, is_standard_function, is_system_task, queries_type,
    written_argument_positions, BitQuery,
};
use crate::typing::{
    indexed_width_error, operands as written_operands, replication_count_error, zero_count_select,
    Evaluator, Index, OperandUse, WrittenCast, EMPTY_BRACES, NO_POSITIVE_OPERAND,
    UNREAD_AGGREGATE_CAST,
};

/// An operand of a chain of operators, read on its own.
struct Operand {
    node: SyntaxNode,
    /// An operator takes its value, which is then no unpacked aggregate.
    numeric: bool,
    before_target: bool,
    /// The innermost [`Guard`] it stands behind, by index.
    guard: Option<usize>,
}

/// What decides whether an operand of a constant is evaluated (IEEE
/// 1800-2017 §11.3.5), inside the guard `outer`.
struct Guard {
    outer: Option<usize>,
    /// The condition of a `?:`, and whether the operand is in the arm a true
    /// one takes. `None` for the right-hand side of a logical operator.
    arm: Option<(SyntaxNode, bool)>,
}

/// How an expression is read as the source of an assignment (IEEE 1800
/// §10.8, §10.10): on its own, in the type of a target, or as a value whose
/// target has yet to resolve. A bound or a width of a select is no such
/// source: it is read for its value, as a constant (§11.5.1).
pub(super) enum Read<'a> {
    Alone,
    Constant,
    BeforeTarget,
    In(&'a DataType),
}

impl Read<'_> {
    /// The type of `value` read so. No one asks a bound for its type.
    pub(super) fn of(&self, evaluator: &mut Evaluator<'_>, value: &SyntaxNode) -> DataType {
        match self {
            Self::BeforeTarget => evaluator.type_before_target(value),
            Self::In(target) => evaluator.type_in_target(value, Some(target)),
            Self::Alone => evaluator.type_in_target(value, None),
            Self::Constant => {
                evaluator.check_constant_bound(value);
                DataType::Error
            }
        }
    }
}

/// The assignment rules to apply now or once a hierarchical name resolves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AssignmentKind {
    /// A statement or a variable initializer.
    Procedural,
    /// A continuous assignment, explicit or in a net declaration (§10.3).
    Net,
}

/// The constraints on a positional select in a connection or a driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SelectOperand {
    /// A bit index or indexed base on a read may vary at runtime.
    Index,
    /// A range bound or a driven position must be constant.
    Constant,
    /// An indexed width must also be positive.
    Width,
    /// A driven associative array key is fixed but need not be integral.
    DrivenKey,
}

impl ImplicitNets {
    pub(super) fn connection(driven: bool) -> Self {
        if driven {
            Self::Target
        } else {
            Self::Input
        }
    }

    /// Parentheses preserve a destination. Concatenations, streams and
    /// assignment patterns contain further destinations (§10.9, §11.4.14.3, A.8.5).
    pub(super) fn operand(self, kind: SyntaxKind) -> Self {
        if self == Self::Target
            && !matches!(
                kind,
                EXPR | PAREN_EXPR
                    | CONCAT
                    | STREAM_CONCAT
                    | PATH_EXPR
                    | ASSIGN_PATTERN
                    | TYPED_ASSIGN_PATTERN
            )
        {
            Self::None
        } else {
            self
        }
    }
}

/// The selects of the value a node gives. A select before the last name of
/// a path chooses an instance: its index is a constant (IEEE 1800 §23.6),
/// which declares no net.
pub(super) fn value_selects(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + '_ {
    let last = node.child_nodes(PATH_NAME).last();
    let named = last.map(|name| name.text_range().start);
    node.child_nodes(SELECT)
        .filter(move |select| named.is_none_or(|name| select.text_range().start > name))
}

impl Elaborator<'_> {
    /// Lowers an expression node to an expression of the design.
    pub(crate) fn lower_expr(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let loc = self.loc(node);
        // A recovered expression may be missing operands or have an ERROR
        // in their place. Its parser diagnostic already explains the failure.
        if node.contains_error_node() {
            return self.unread_expr(loc);
        }
        let ctx = Ctx {
            implicit_nets: ctx.implicit_nets.operand(node.kind()),
            destination: ctx.destination
                && matches!(
                    node.kind(),
                    EXPR | PAREN_EXPR | CONCAT | PATH_EXPR | ASSIGN_PATTERN | TYPED_ASSIGN_PATTERN
                ),
            ..ctx
        };
        match node.kind() {
            EXPR => {
                let Some(inner) = node
                    .children_with_tokens()
                    .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
                else {
                    return self.unread_expr(loc);
                };
                match inner {
                    Node(inner) => self.lower_expr(ctx, &inner),
                    Token(token) => match token.kind() {
                        STRING => self.string_const(&token),
                        _ => {
                            self.unsupported(Section::SvExpressions, loc, "a keyword literal");
                            self.unread_expr(loc)
                        }
                    },
                }
            }
            NUMBER => {
                let value = self.number(node);
                self.builder.add_expr(Expr {
                    kind: ExprKind::Const(value),
                    loc,
                })
            }
            PATH_EXPR => {
                let expr = self.path(ctx, node);
                self.array_operand_type(ctx, node, expr);
                expr
            }
            PAREN_EXPR => match node.children().next() {
                Some(inner) => self.lower_expr(ctx, &inner),
                None => {
                    self.unsupported(Section::Expressions, loc, "an empty parenthesis");
                    self.unread_expr(loc)
                }
            },
            UNARY_EXPR => {
                let unary = ast::UnaryExpr::from_syntax(node.clone());
                // The operand is a node, or a string literal, which is a
                // token of the operator's node.
                let (Some(text), Some(operand)) = (unary.op(), ast::first_expr(node)) else {
                    self.unsupported(Section::SvExpressions, loc, "a unary operator");
                    return self.unread_expr(loc);
                };
                let Some(op) = unary_op(text) else {
                    self.unsupported(Section::SvExpressions, loc, "a unary operator");
                    return self.unread_expr(loc);
                };
                let operand = self.operand(ctx, &operand);
                let expr = self.builder.add_expr(Expr {
                    kind: ExprKind::Unary { op, operand },
                    loc,
                });
                self.array_operand_type(ctx, node, expr);
                expr
            }
            BINARY_EXPR => {
                let expr = self.binary(ctx, node);
                self.array_operand_type(ctx, node, expr);
                expr
            }
            CONDITIONAL_EXPR => {
                let operands = self.operands(ctx, node, 3);
                let kind = ExprKind::Conditional {
                    cond: operands[0],
                    then: operands[1],
                    otherwise: operands[2],
                };
                let expr = self.builder.add_expr(Expr { kind, loc });
                self.array_operand_type(ctx, node, expr);
                expr
            }
            CONCAT => {
                let mut parts = Vec::new();
                for written in ast::all_exprs(node.clone()) {
                    self.require_sized(ctx, &written);
                    parts.push(self.concatenated(ctx, &written));
                }
                if ctx.fold_selects {
                    self.require_positive_operand(&parts, loc);
                }
                let kind = ExprKind::Concat(parts.into_boxed_slice());
                let concat = self.builder.add_expr(Expr { kind, loc });
                self.selects(ctx, node.child_nodes(SELECT), concat, loc)
            }
            REPLICATION => self.replication(ctx, node),
            CALL => {
                let expr = self.call(ctx, node, CallSite::Value);
                self.array_operand_type(ctx, node, expr);
                expr
            }
            CAST_EXPR => self.cast(ctx, node, loc),
            MIN_TYP_MAX => {
                let operands = self.operands(ctx, node, 3);
                let kind = ExprKind::MinTypMax {
                    min: operands[0],
                    typ: operands[1],
                    max: operands[2],
                };
                self.builder.add_expr(Expr { kind, loc })
            }
            kind => {
                // Streams and assignment patterns still declare their scalar
                // destinations even though the write cannot be lowered yet
                // (§6.10, §10.9, §11.4.14.3).
                let driven = ctx.implicit_nets == ImplicitNets::Target;
                if matches!(kind, STREAM_CONCAT | ASSIGN_PATTERN | TYPED_ASSIGN_PATTERN) {
                    self.declare_assigned_nets(ctx, node);
                }
                let (section, what) = unread_expression(kind, driven || ctx.destination);
                self.unsupported(section, loc, what);
                self.unread_expr(loc)
            }
        }
    }

    /// A static cast `type'(operand)` (IEEE 1800 §6.24.1). The target is
    /// read from what the cast writes, so an operand whose type waits for a
    /// hierarchical name takes it too; what the operand may be is the typing
    /// layer's to say.
    fn cast(&mut self, ctx: Ctx, node: &SyntaxNode, loc: Loc) -> ExprId {
        let cast = ast::CastExpr::from_syntax(node.clone());
        let Some(written) = cast.expression() else {
            self.unsupported(Section::SvExpressions, loc, "a cast with no operand");
            return self.unread_expr(loc);
        };
        let Some(target) = self.cast_target(ctx, &cast, loc) else {
            return self.unread_expr(loc);
        };
        self.operator_operands += 1;
        let operand = self.lower_expr(ctx, &written);
        self.operator_operands -= 1;
        let kind = ExprKind::Cast { target, operand };
        let expr = self.builder.add_expr(Expr { kind, loc });
        if self.awaits_type(operand) {
            self.check_cast_later(ctx, target, operand, loc);
        } else if self
            .operand_type(ctx, node, Code::Assignment)
            .is_some_and(|ty| ty.is_aggregate())
        {
            // `cast_target` already refused explicit unpacked targets. Only
            // `const'` can give the operand's aggregate type here (§6.24.1).
            // A hierarchical operand goes through `check_cast_operand` later.
            let what = "a `const` cast of an unpacked array or struct";
            self.unsupported(Section::SvExpressions, loc, what);
        }
        self.array_operand_type(ctx, node, expr);
        expr
    }

    /// The rules of a cast (IEEE 1800 §6.24.1) for an operand named
    /// through a hierarchy, whose type is known once the name resolves.
    pub(super) fn check_cast_operand(&mut self, target: CastTarget, ty: &DataType, loc: Loc) {
        if let CastTarget::Type(id) = target {
            let target_type = plan::data_type(self.design().r#type(id));
            if let Some(message) = target_type.cast_operand_error(ty) {
                self.error(Code::Assignment, loc, message);
                return;
            }
        }
        let message = match (target, ty) {
            (_, DataType::Error) => return,
            (CastTarget::Const, _) => return,
            (_, ty) if ty.is_aggregate() => {
                self.unsupported(Section::Typing, loc, UNREAD_AGGREGATE_CAST);
                return;
            }
            (CastTarget::Size(_), DataType::String) => {
                "the operand of a size cast shall be an integral value, and this is a string"
                    .to_owned()
            }
            (CastTarget::Signing { .. }, ty) if !ty.is_integral() => {
                format!("`{ty}` has no bits to sign or to unsign")
            }
            _ => return,
        };
        self.error(Code::Assignment, loc, message);
    }

    /// What a cast converts to, in the scope the cast stands in. `None`
    /// where the reading reported why there is none.
    fn cast_target(&mut self, ctx: Ctx, cast: &ast::CastExpr, loc: Loc) -> Option<CastTarget> {
        let lowered = self.lowered();
        let read = self.with_expression_site(ctx, loc, |site| {
            plan::query_expression_resolved(
                self.hierarchy,
                ctx.plan_scope,
                site,
                lowered,
                |evaluator| evaluator.written_cast(cast).ok(),
            )
        });
        let written = match read {
            Ok(written) => written?,
            Err(problems) => {
                for mut problem in problems {
                    if problem.code == Code::Parameter {
                        problem.code = Code::Assignment;
                    }
                    self.hierarchy_diagnostic(&problem);
                }
                return None;
            }
        };
        Some(match written {
            WrittenCast::Size(width) => CastTarget::Size(width),
            WrittenCast::Signing(signed) => CastTarget::Signing { signed },
            WrittenCast::Const => CastTarget::Const,
            WrittenCast::Type(DataType::Error) => return None,
            WrittenCast::Type(ty) => {
                if matches!(ty, DataType::Void | DataType::Chandle | DataType::Event) {
                    self.error(
                        Code::Assignment,
                        loc,
                        format!("a value cannot be cast to `{ty}`"),
                    );
                    return None;
                }
                let Some(held) = plan::elaborated_type(&ty).filter(|_| !ty.is_aggregate()) else {
                    let name = cast
                        .type_text()
                        .map_or_else(|| ty.to_string(), str::to_owned);
                    self.unsupported(Section::SvExpressions, loc, &format!("a cast to `{name}`"));
                    return None;
                };
                CastTarget::Type(self.builder.add_type(held))
            }
        })
    }

    /// Lowers an expression as the typed view gives it: a node, a string
    /// literal or a keyword literal.
    pub(crate) fn written(&mut self, ctx: Ctx, written: &Written) -> ExprId {
        match written {
            Written::Node(kind) => self.lower_expr(ctx, kind.syntax()),
            Written::Str(token) => self.string_const(token),
            Written::Token(token) => {
                let loc = self.token_loc(token);
                self.unsupported(Section::SvExpressions, loc, "a keyword literal");
                self.unread_expr(loc)
            }
        }
    }

    /// An expression elaboration could not read; the caller reports it.
    pub(crate) fn unread_expr(&mut self, loc: Loc) -> ExprId {
        self.builder.add_expr(Expr {
            kind: ExprKind::Unsupported,
            loc,
        })
    }

    /// A binary operator with its operands, and the operators its left
    /// operand is a chain of. Operators of one precedence group to the left
    /// (IEEE 1364-2005 §5.1.2; IEEE 1800 §11.3.2), so `a + b + c + ...` is a
    /// tree as deep as it is long, which the parser reads without a limit.
    /// The operators still to lower sit in a list, not in one stack frame
    /// each; every other nesting of expressions is bounded by the parser.
    fn binary(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        // From the outermost operator inward, each with the operands after
        // its left one.
        let mut chain = Vec::new();
        let mut node = node.clone();
        let mut left = loop {
            let mut written = self.written_operands(&node, 2).into_iter();
            let first = written.next();
            chain.push((node, written));
            match first {
                Some(Written::Node(ast::ExprKind::Binary(inner))) => {
                    node = inner.syntax().clone();
                }
                first => break first.map(|first| self.operand(ctx, &first)),
            }
        };
        while let Some((node, written)) = chain.pop() {
            let loc = self.loc(&node);
            let mut operands: Vec<ExprId> = left.into_iter().collect();
            operands.extend(written.map(|expr| self.operand(ctx, &expr)));
            while operands.len() < 2 {
                operands.push(self.unread_expr(loc));
            }
            let binary = ast::BinaryExpr::from_syntax(node);
            let op = binary.op_token().and_then(|token| binary_op(token.kind()));
            let kind = match op {
                Some(op) => ExprKind::Binary {
                    op,
                    lhs: operands[0],
                    rhs: operands[1],
                },
                None => {
                    self.unsupported(Section::SvExpressions, loc, "a binary operator");
                    ExprKind::Unsupported
                }
            };
            left = Some(self.builder.add_expr(Expr { kind, loc }));
        }
        left.expect("the chain holds the operator it starts from")
    }

    /// The operands of a node as written; a count other than `count` is
    /// reported.
    fn written_operands(&mut self, node: &SyntaxNode, count: usize) -> Vec<Written> {
        let written: Vec<Written> = ast::all_exprs(node.clone()).collect();
        if written.len() != count {
            let loc = self.loc(node);
            self.unsupported(
                Section::Expressions,
                loc,
                "an expression with a missing operand",
            );
        }
        written
    }

    /// An operand of an operator expression, lowered within
    /// [`Self::operator_operands`]: an instance array reads the width of
    /// an operator expression alone, never of an operand within one.
    fn operand(&mut self, ctx: Ctx, written: &Written) -> ExprId {
        self.operator_operands += 1;
        let expr = self.written(ctx, written);
        self.operator_operands -= 1;
        expr
    }

    /// The `count` operands of a node, each lowered; a missing operand is
    /// reported.
    fn operands(&mut self, ctx: Ctx, node: &SyntaxNode, count: usize) -> Vec<ExprId> {
        let mut operands: Vec<ExprId> = self
            .written_operands(node, count)
            .iter()
            .map(|expr| self.operand(ctx, expr))
            .collect();
        while operands.len() < count {
            operands.push(self.unread_expr(self.loc(node)));
        }
        operands
    }

    /// An operand of a concatenation in an instance array's actual shall be
    /// sized (IEEE 1364-2005 §5.1.14; IEEE 1800 §11.4.12). The typing of a
    /// process expression says so; the actual is split here, so it is said
    /// while the written form is still known.
    fn require_sized(&mut self, ctx: Ctx, written: &Written) {
        if ctx.array_actual
            && written
                .node()
                .is_some_and(crate::typing::is_unsized_literal)
        {
            self.error(
                Code::Connection,
                self.range(written.text_range()),
                "an operand of a concatenation shall be sized".to_owned(),
            );
        }
    }

    /// Keep the self-determined type of an array operand while its syntax
    /// is available (IEEE 1800 §11.5.1, §11.6.1). Operators type their own
    /// operands in context. Names and resolved functions already have a
    /// declared type, and a single vector select has a known bit range.
    fn array_operand_type(&mut self, ctx: Ctx, node: &SyntaxNode, expr: ExprId) {
        if !ctx.array_actual || self.operator_operands != 0 {
            return;
        }
        match self.design().expr(expr).kind {
            ExprKind::Select { base, .. } if self.vector_object(base).is_some() => return,
            ExprKind::Select { .. }
            | ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Conditional { .. }
            | ExprKind::Cast { .. }
            | ExprKind::Call {
                callee: Callee::System(_) | Callee::Cast(_),
                ..
            } => {}
            _ => return,
        }
        let typed = self.with_expression_site(ctx, self.loc(node), |site| {
            plan::expression_type_resolved(
                self.hierarchy,
                ctx.plan_scope,
                node,
                site,
                plan::Lowered {
                    fixed_slices: &self.fixed_slices,
                    ..plan::Lowered::default()
                },
            )
        });
        if let Ok(ty) = typed {
            if ty.is_integral() {
                self.array_types.insert(expr, ty);
            }
        }
    }

    // A packed replication needs a constant count (§11.4.12.1). A string
    // replication can read the count at runtime (§6.16), even when a
    // subsequent byte select makes the result integral.
    fn replication(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let loc = self.loc(node);
        let replication = ast::Replication::from_syntax(node.clone());
        let (Some(count), Some(operand)) = (replication.count(), replication.operand()) else {
            self.unsupported(Section::Expressions, loc, "a replication");
            return self.unread_expr(loc);
        };
        // A hierarchical part can still turn out to be a string. Allow
        // its count to resolve too, without declaring an implicit net for
        // an unknown packed count. The built hierarchy already holds the
        // type of such a part of a connection: where it is a string, the
        // count is the runtime operand it is beside a local string.
        let string = self.string_count_type(ctx, &count, operand.syntax(), &[]);
        let count_ctx = if string.is_some()
            || self.hierarchy.scopes[ctx.plan_scope].repeats_hierarchical_string(loc)
        {
            ctx
        } else if ctx.fold_selects && node.language().is_systemverilog() {
            ctx.with_implicit_nets(ImplicitNets::None)
        } else {
            ctx.constant_operand()
        };
        let lowered_count = self.lower_expr(count_ctx, &count);
        let needs_runtime = self.fold_operand(ctx, &count, lowered_count);
        let mut parts = Vec::new();
        for written in ast::all_exprs(operand.syntax().clone()) {
            self.require_sized(ctx, &written);
            parts.push(self.concatenated(ctx, &written));
        }
        if ctx.fold_selects {
            self.require_positive_operand(&parts, self.loc(operand.syntax()));
        }
        let replication = self.builder.add_expr(Expr {
            kind: ExprKind::Replicate {
                count: lowered_count,
                parts: parts.into_boxed_slice(),
            },
            loc,
        });
        if ctx.fold_selects {
            if let Some(replication) = self.retype_later(ctx, replication, node) {
                self.check_later(
                    ctx,
                    Check::ReplicationCount {
                        replication,
                        needs_runtime,
                    },
                );
            } else {
                self.check_replication_count(self.loc(&count), string, needs_runtime);
                if !needs_runtime {
                    self.check_packed_count(ctx, node, replication, &[]);
                }
            }
        }
        self.selects(ctx, node.child_nodes(SELECT), replication, loc)
    }

    /// A single string makes the concatenation a string. Inspect each
    /// part even if another name has yet to introduce an implicit net.
    pub(super) fn string_count_type(
        &self,
        ctx: Ctx,
        count: &SyntaxNode,
        inner: &SyntaxNode,
        hierarchical: &[(SyntaxNode, DataType)],
    ) -> Option<DataType> {
        if !inner.language().is_systemverilog() {
            return None;
        }
        self.with_expression_site(ctx, self.loc(count), |site| {
            plan::inspect_expression_resolved(
                self.hierarchy,
                ctx.plan_scope,
                site,
                plan::Lowered {
                    hierarchical,
                    ..self.lowered()
                },
                |evaluator| {
                    evaluator
                        .allows_runtime_count(inner)
                        .then(|| evaluator.type_of(count))
                },
            )
            .0
        })
    }

    pub(super) fn check_replication_count(
        &mut self,
        loc: Loc,
        string: Option<DataType>,
        needs_runtime: bool,
    ) {
        match string {
            Some(ty) if ty != DataType::Error && !ty.is_integral() => self.error(
                Code::Range,
                loc,
                format!("a string replication requires an integral count, found `{ty}`"),
            ),
            None if needs_runtime => self.nonconstant_operand(loc),
            _ => {}
        }
    }

    /// A constant count of a packed replication is no negative number, and
    /// zero stands only among the operands of a concatenation (IEEE 1800
    /// §11.4.12.1). A count that needs a runtime value is reported as one,
    /// and a count the evaluator cannot fold is no error of the source.
    pub(super) fn check_packed_count(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        replication: ExprId,
        hierarchical: &[(SyntaxNode, DataType)],
    ) {
        let syntax = ast::Replication::from_syntax(node.clone());
        let (Some(count), Some(inner)) = (syntax.count(), syntax.operand()) else {
            return;
        };
        let read = self.inspect_operand(ctx, &count, hierarchical, |evaluator| {
            evaluator.packed_count(&count, inner.syntax())
        });
        let read = match read {
            Ok(Some(read)) => read,
            Ok(None) => return,
            Err(message) => return self.invalid_constant(self.loc(&count), &message),
        };
        let in_concatenation = self.concatenated.contains(&self.loc(node));
        if let Some(message) = replication_count_error(&read, in_concatenation) {
            self.invalid_constant(self.loc(&count), message);
        } else if let Some(message) = zero_count_select(&read, node) {
            self.unsupported(Section::Expressions, self.loc(node), message);
        } else if read == (Index::Known { number: 0 }) {
            self.zero_replications.insert(replication);
            // A count read through the hierarchy is known after the
            // concatenation is lowered.
            let around = self
                .replications_alone
                .iter()
                .position(|(parts, _)| parts.contains(&replication));
            if let Some(around) = around {
                let (parts, loc) = self.replications_alone.swap_remove(around);
                self.require_positive_operand(&parts, loc);
            }
        }
    }

    /// Lowers an operand of a concatenation. A replication that is one,
    /// grouped or not, can have a count of zero (§11.4.12.1).
    fn concatenated(&mut self, ctx: Ctx, written: &Written) -> ExprId {
        if let Some(node) = written.node().filter(|_| ctx.fold_selects) {
            let operand = ungrouped(node);
            if operand.kind() == REPLICATION {
                let loc = self.loc(&operand);
                self.concatenated.insert(loc);
            }
        }
        self.written(ctx, written)
    }

    /// An operand of a positive size stands beside the replications with a
    /// count of zero (§11.4.12.1).
    fn require_positive_operand(&mut self, parts: &[ExprId], loc: Loc) {
        let replicated =
            |part: &ExprId| matches!(self.design().expr(*part).kind, ExprKind::Replicate { .. });
        if parts.is_empty() || !parts.iter().all(replicated) {
            return;
        }
        if parts
            .iter()
            .all(|part| self.zero_replications.contains(part))
        {
            self.invalid_constant(loc, NO_POSITIVE_OPERAND);
        } else {
            self.replications_alone.push((parts.to_vec(), loc));
        }
    }

    /// All positions are integral. An indexed width must also be positive
    /// (IEEE 1800 §11.5.1). An associative key follows its declared type,
    /// and an instance array checks index types before splitting the actual.
    pub(super) fn check_select_operand(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        kind: SelectOperand,
        hierarchical: &[(SyntaxNode, DataType)],
    ) {
        if kind == SelectOperand::DrivenKey || (ctx.array_actual && kind != SelectOperand::Width) {
            return;
        }
        let position = self.inspect_operand(ctx, node, hierarchical, |evaluator| {
            if kind == SelectOperand::Width {
                evaluator.constant_position(node)
            } else {
                evaluator.check_index_type(node).map(|()| None)
            }
        });
        match position {
            Ok(Some(width)) => {
                if let Some(message) = indexed_width_error(&width) {
                    self.invalid_constant(self.loc(node), message);
                }
            }
            // Arrays report a bad type once, before splitting the actual.
            Err(message) if !ctx.array_actual => self.invalid_constant(self.loc(node), &message),
            _ => {}
        }
    }

    fn invalid_constant(&mut self, loc: Loc, message: &str) {
        if !self.reported_in_apart_from_selects(loc) {
            self.error(Code::Range, loc, message.to_owned());
        }
    }

    // ---- names ----------------------------------------------------------

    /// A name with its selects: the object it resolves to, then a select
    /// per `[ ... ]` after it (IEEE 1364-2005 §5.2.1).
    fn path(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let path = ast::PathExpr::from_syntax(node.clone());
        let loc = self.loc(node);
        let segments: Vec<String> = path.segments().collect();
        if segments.len() > 1 {
            return self.dotted_name(ctx, node, loc);
        }
        if path.is_system() {
            if path.selects().next().is_some() {
                self.unsupported(Section::SystemCalls, loc, "a select of a system name");
                return self.unread_expr(loc);
            }
            return self.call(ctx, node, CallSite::Value);
        }
        let Some(name) = segments.first() else {
            self.unsupported(Section::Expressions, loc, "an empty name");
            return self.unread_expr(loc);
        };
        let selected = path.selects().next().is_some();
        let implicit = ctx.implicit_nets != ImplicitNets::None && implicit_name(node).is_some();
        let Some(object) = self.expression_object(ctx, name, loc, implicit) else {
            return self.unread_expr(loc);
        };
        let base = self.builder.add_expr(Expr {
            kind: ExprKind::Ref(object),
            loc,
        });
        let expr = self.selects(ctx, node.child_nodes(SELECT), base, loc);
        // Only the declaration distinguishes a scalar from [0:0]. Check
        // it here even when the consumer never asks for a type, as in
        // $display(x[0]). Arrays check the whole actual before splitting.
        if selected
            && !ctx.array_actual
            && (ctx.implicit_nets == ImplicitNets::Input || self.is_scalar_object(object))
        {
            self.check_select_dimensions(expr);
        }
        expr
    }

    /// The `[ ... ]` after a name, a concatenation or a replication, each a
    /// select of what precedes it. The operands of a concatenation or of a
    /// replication are one unsigned vector (IEEE 1800-2017 Annex A.8.1,
    /// A.8.4; §11.4.12), read as a select reads a name (§11.5.1).
    pub(super) fn selects(
        &mut self,
        ctx: Ctx,
        selects: impl Iterator<Item = SyntaxNode>,
        base: ExprId,
        loc: Loc,
    ) -> ExprId {
        let mut id = base;
        let mut refused = false;
        let unpacked = self.unpacked_dimensions(base);
        for (index, select) in selects.enumerate() {
            let select_loc = self.loc(&select);
            // The first select past the unpacked dimensions is a packed
            // select; it is reported once for the name.
            if !refused && index >= unpacked {
                refused = self.refuse_select_of_vectored_net(base, select_loc);
            }
            let kind = match self.select(ctx, &select, id) {
                Some(select) => ExprKind::Select { base: id, select },
                None => ExprKind::Unsupported,
            };
            id = self.builder.add_expr(Expr {
                kind,
                loc: Loc {
                    end: select_loc.end,
                    ..loc
                },
            });
        }
        id
    }

    /// The unpacked dimensions of the object `base` names, 0 for anything
    /// else: a select of a `vectored` net reads a whole word before them.
    pub(super) fn unpacked_dimensions(&self, base: ExprId) -> usize {
        match self.design().expr(base).kind {
            ExprKind::Ref(object) => {
                let ty = self.design().object(object).ty;
                self.design().r#type(ty).unpacked.len()
            }
            _ => 0,
        }
    }

    /// A bit or part select of a `vectored` net is refused: the standards
    /// let an implementation restrict it (IEEE 1364-2005 §4.3.2; IEEE
    /// 1800-2023 §6.9.2), and iapyx does. Reports it once and says whether
    /// it did; the expression keeps the select.
    pub(super) fn refuse_select_of_vectored_net(&mut self, base: ExprId, loc: Loc) -> bool {
        let name = match self.design().expr(base).kind {
            ExprKind::Ref(object) if self.is_vectored_net(object) => {
                self.design().object(object).name.clone()
            }
            _ => return false,
        };
        self.refuse_vectored_select(&name, loc);
        true
    }

    /// Whether a net's declaration marks it `vectored`.
    pub(crate) fn is_vectored_net(&self, object: ObjectId) -> bool {
        self.design()
            .object(object)
            .net
            .as_ref()
            .and_then(|props| props.vector)
            == Some(VectorKind::Vectored)
    }

    /// Reports a bit or part select of the `vectored` net `name`.
    pub(crate) fn refuse_vectored_select(&mut self, name: &str, loc: Loc) {
        self.error(
            Code::Syntax,
            loc,
            format!(
                "`{name}` is declared `vectored`: iapyx does not read a bit or part select of it \
                 (an implementation choice, IEEE 1364-2005 §4.3.2; IEEE 1800-2023 §6.9.2)"
            ),
        );
    }

    /// Keep constant operands for connection and timing checks. Return
    /// whether evaluation needed a runtime value. A failed fold alone
    /// proves nothing about constancy, and a type query can read a net
    /// without needing its value (IEEE 1800 §11.2.1).
    fn fold_operand(&mut self, ctx: Ctx, node: &SyntaxNode, expr: ExprId) -> bool {
        if !ctx.fold_selects
            || matches!(
                self.design().expr(expr).kind,
                ExprKind::Const(_) | ExprKind::Unsupported
            )
        {
            return false;
        }
        let evaluated = self.with_expression_site(ctx, self.loc(node), |site| {
            plan::expression_resolved(self.hierarchy, ctx.plan_scope, node, site)
        });
        if let Some(value) = evaluated.value.to_i128() {
            self.folded_operands.insert(expr, value);
            if let Ok(value) = i64::try_from(value) {
                self.builder
                    .specify_facts()
                    .select_constants
                    .insert(expr, value);
            }
        }
        evaluated.needs_runtime_value
    }

    /// A hierarchical name has no type in the first fold, which can also
    /// stop before a runtime read such as `n` in `n + $bits(top.m)`.
    fn validate_position(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        expr: ExprId,
        runtime: bool,
        kind: SelectOperand,
    ) {
        if kind != SelectOperand::Index && runtime {
            self.nonconstant_operand(self.loc(node));
        } else if let Some(operand) = self.retype_later(ctx, expr, node) {
            self.check_later(ctx, Check::SelectOperand { operand, kind });
        } else {
            self.check_select_operand(ctx, node, kind, &[]);
        }
    }

    pub(super) fn nonconstant_operand(&mut self, loc: Loc) {
        if !self.reported_in_apart_from_selects(loc) {
            self.error(
                Code::Range,
                loc,
                "a constant expression is required here".to_owned(),
            );
        }
    }

    /// What one `[ ... ]` after a name selects. In a process expression a
    /// specparam can supply a constant part-select operand or width, or the
    /// index or base (IEEE 1800 §11.5.1 and A.8.4).
    fn select(&mut self, ctx: Ctx, node: &SyntaxNode, base: ExprId) -> Option<Select> {
        // A continuous driver needs a constant bit index or part-select
        // base on a net or packed variable (IEEE 1364-2005 §6.1, IEEE
        // 1800-2017 §10.2 Table 10-1). An output connection is such a
        // driver (§23.3.3). We also require a fixed destination for an
        // unpacked element or string byte, which the table does not list.
        // Instance arrays check the folded destination before splitting
        // it and report an unknown index at the whole select.
        let driven = ctx.implicit_nets == ImplicitNets::Target && !ctx.array_actual;
        let destination = driven || ctx.destination;
        // A bound of a destination is a value, not a destination itself.
        let ctx = Ctx {
            destination: false,
            ..ctx
        };
        let ctx = if ctx.implicit_nets == ImplicitNets::Target {
            ctx.with_implicit_nets(ImplicitNets::None)
        } else {
            ctx
        };
        let written: Vec<SyntaxNode> = ast::exprs(node).collect();
        let token = node
            .children_with_tokens()
            .find(|element| matches!(element.kind(), PLUS_COLON | DASH_COLON))
            .map(|token| token.kind());
        // Even on a read, both bounds of a part-select and the width
        // of an indexed one must be constant (§11.5.1).
        let range = written.len() == 2 && token.is_none();
        let single = written.len() == 1;
        let bounds: Vec<_> = written
            .into_iter()
            .enumerate()
            .map(|(position, bound)| {
                let decimal = literal::decimal_index(&bound);
                let keyed =
                    single && (ctx.fold_selects || decimal.is_some()) && self.keyed_by_value(base);
                let kind = if position == 1 && token.is_some() {
                    SelectOperand::Width
                } else if driven && keyed {
                    SelectOperand::DrivenKey
                } else if driven || range {
                    SelectOperand::Constant
                } else {
                    SelectOperand::Index
                };
                // A directly written wide position keeps all its bits, as the
                // constant evaluator reads it. A key of an associative array
                // is a value and takes the ordinary rule.
                let operand = match decimal {
                    Some(value) if !keyed => {
                        let loc = self.loc(&bound);
                        if kind == SelectOperand::Width && ctx.fold_selects {
                            self.check_select_operand(ctx, &bound, kind, &[]);
                        }
                        self.index_expr(value, loc)
                    }
                    _ => {
                        let expr = self.lower_expr(
                            if kind == SelectOperand::Index {
                                ctx
                            } else {
                                ctx.constant_operand()
                            },
                            &bound,
                        );
                        let runtime = self.fold_operand(ctx, &bound, expr);
                        if ctx.fold_selects && (!keyed || driven) {
                            self.validate_position(ctx, &bound, expr, runtime, kind);
                        }
                        if destination {
                            // The bounds of a destination are no operand of
                            // a value a rule reads, so each is read here.
                            if range || kind == SelectOperand::Width {
                                self.check_constant_bound(ctx, &bound, expr);
                            } else {
                                self.check_value(ctx, &bound, expr, None, Code::Range);
                            }
                        }
                        expr
                    }
                };
                (bound, operand)
            })
            .collect();
        match bounds.as_slice() {
            [(_, index)] => Some(Select::Bit(*index)),
            [(msb, first), (lsb, second)] => {
                let select = match token {
                    Some(PLUS_COLON) => Select::Up {
                        base: *first,
                        width: *second,
                    },
                    Some(DASH_COLON) => Select::Down {
                        base: *first,
                        width: *second,
                    },
                    _ => Select::Part {
                        left: *first,
                        right: *second,
                    },
                };
                if let Select::Part { .. } = select {
                    self.refuse_reversed_part_select(
                        ctx,
                        node,
                        base,
                        [(msb, *first), (lsb, *second)],
                    );
                }
                if ctx.initializer.is_some() || ctx.array_actual {
                    self.check_fixed_slice(ctx, node, base, &bounds, &select);
                }
                Some(select)
            }
            _ => {
                let loc = self.loc(node);
                self.unsupported(Section::Expressions, loc, "a select");
                None
            }
        }
    }

    /// Whether a select of `base` looks a key up in an associative array
    /// rather than naming a position.
    fn keyed_by_value(&self, base: ExprId) -> bool {
        matches!(
            self.stored_type(base),
            Some(DataType::Array(array))
                if matches!(array.dims.first(), Some(ArrayDimension::Associative(_)))
        )
    }

    /// Refuses a part select whose bounds run against the direction of the
    /// declaration (IEEE 1800-2017 §11.5.1), at the select. Lowering reads
    /// it in every position it lowers a select, a value or a target, where
    /// the typing layer is asked about the value of an assignment alone
    /// and finds the same error: there it is this report alone.
    /// It is read where lowering knows the type of what is selected and
    /// both bounds; a select of a statement that cannot run is read
    /// whatever the order of its bounds, as the typing layer reads it
    /// ([`Self::lower_untaken`]).
    fn refuse_reversed_part_select(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        base: ExprId,
        bounds: [(&SyntaxNode, ExprId); 2],
    ) {
        if self.in_untaken_branch(node) {
            return;
        }
        let Some(ty) = self.stored_type(base).or_else(|| self.braced_type(base)) else {
            return;
        };
        let [(msb, left), (lsb, right)] = bounds;
        let Some((msb, lsb)) = self
            .select_constant(ctx, msb, left)
            .zip(self.select_constant(ctx, lsb, right))
        else {
            return;
        };
        if let Some(message) = crate::typing::reversed_part_select(&ty, msb, lsb) {
            let loc = self.loc(node);
            self.reversed_part_selects.insert(loc);
            self.error(Code::Assignment, loc, message.to_owned());
        }
    }

    /// The type a part select of a concatenation or of a replication takes
    /// its direction from: the unsigned vector of the bits it holds,
    /// `[width-1:0]` (IEEE 1800-2017 §11.4.12), where lowering reads that
    /// width. `None` for anything else, and for one of no bit.
    fn braced_type(&self, expr: ExprId) -> Option<DataType> {
        match self.design().expr(expr).kind {
            ExprKind::Concat(_) | ExprKind::Replicate { .. } => {}
            _ => return None,
        }
        let width = u32::try_from(self.connection_width(expr)?).ok()?;
        (width > 0).then(|| DataType::vector(width, Sign::Unsigned))
    }

    /// The value of a constant operand of a select: a literal from what
    /// lowering holds, and any other constant expression, a parameter or a
    /// specparam among them (IEEE 1800-2017 §11.5.1), read in the scope of
    /// the select without publishing what the reading reports. `None`
    /// where it is not a constant the instance knows.
    fn select_constant(&self, ctx: Ctx, node: &SyntaxNode, lowered: ExprId) -> Option<i128> {
        if let Some(value) = self.design_constant(lowered) {
            return Some(value);
        }
        let loc = self.loc(node);
        self.with_expression_site(ctx, loc, |site| {
            plan::expression_resolved(self.hierarchy, ctx.plan_scope, node, site)
        })
        .value
        .to_i128()
    }

    // ---- calls ----------------------------------------------------------

    /// A call: a system task or function by name, or a task or a function
    /// of the design by the name it is declared under. A call through a
    /// hierarchy, `u.f(1)`, is held until its path names the task or the
    /// function it calls, and is the expression that waits. `site` is where
    /// the call is written.
    pub(super) fn call(&mut self, ctx: Ctx, node: &SyntaxNode, site: CallSite) -> ExprId {
        let call = ast::Call::cast(node.clone());
        let loc = self.loc(node);
        let Some(callee) = call
            .as_ref()
            .and_then(ast::Call::callee)
            .or_else(|| ast::PathExpr::cast(node.clone()))
        else {
            self.unsupported(Section::Expressions, loc, "a call");
            return self.unread_expr(loc);
        };
        let list = call.as_ref().and_then(ast::Call::args);
        let name = callee.name().unwrap_or_default();
        let system = callee.is_system() && !matches!(name, "$unit" | "$root");
        if let Err(error) = crate::body_rules::check_call_syntax(&callee, call.as_ref()) {
            self.refuse_call(self.range(error.range), error.message);
            return self.unread_expr(loc);
        }
        if system {
            return self.system_call(ctx, name, list, loc, site);
        }
        let verilog_2005 = !node.language().is_systemverilog();
        if name == "$unit"
            || callee
                .syntax()
                .children_with_tokens()
                .any(|child| child.kind() == COLON2)
        {
            let path = callee.segments().collect::<Vec<_>>().join(".");
            self.unsupported(
                Section::TasksFunctions,
                loc,
                &format!("a call of a task or a function through a scope, `{path}`"),
            );
            return self.unread_expr(loc);
        }
        if callee.segments().nth(1).is_some() || name == "$root" {
            return self.call_through_hierarchy(ctx, callee.syntax(), call, loc, site);
        }
        if node.child_node(WITH_CLAUSE).is_some() {
            self.unsupported(
                Section::TasksFunctions,
                loc,
                "a method call with a `with` clause",
            );
            return self.unread_expr(loc);
        }
        self.user_call(ctx, name, list, loc, site, verilog_2005)
    }

    /// Lower each actual in its written slot, including a final empty slot.
    fn system_actuals(&mut self, ctx: Ctx, name: &str, list: Option<ast::ArgList>) -> Vec<ExprId> {
        let mut args = Vec::new();
        for arg in list.iter().flat_map(|list| list.args()) {
            let arg_loc = self.loc(arg.syntax());
            if arg.is_empty() {
                args.push(self.omitted_argument(arg_loc));
                continue;
            }
            if arg.name().is_some() {
                self.unsupported(Section::SvExpressions, arg_loc, "a named argument");
            }
            let written = arg.expr();
            let written_type = name == "typename"
                && (arg.syntax().child_node(DATA_TYPE).is_some()
                    || matches!(written, Some(Written::Node(ast::ExprKind::Type(_)))));
            if written_type
                || (args.is_empty()
                    && queries_type(name)
                    && self.names_typedef(ctx, written.as_ref()))
            {
                args.push(self.query_type_argument(ctx, name, &arg));
                continue;
            }
            match written {
                Some(written) => {
                    args.push(self.system_call_argument(ctx, name, &written, args.len()));
                }
                None => {
                    self.unsupported(Section::SvExpressions, arg_loc, "an argument");
                    args.push(self.unread_expr(arg_loc));
                }
            }
        }
        // A comma that ends the list leaves one more argument out.
        if let Some(comma) = list.and_then(|list| list.trailing_comma()) {
            let comma_loc = self.token_loc(&comma);
            args.push(self.omitted_argument(comma_loc));
        }
        args
    }

    /// A path such as `t[2:0]` can select a value or add a packed dimension
    /// to a typedef. Only the latter is a type operand (§6.18, §7.4.1).
    /// Apply the same source order as an ordinary value operand so a later
    /// enclosing typedef cannot mask a net introduced by the query itself.
    fn names_typedef(&self, ctx: Ctx, written: Option<&Written>) -> bool {
        let Some(Written::Node(ast::ExprKind::Path(path))) = written else {
            return false;
        };
        let node = path.syntax();
        if path.is_system() || node.child_nodes(PATH_NAME).count() != 1 {
            return false;
        }
        path.name().is_some_and(|name| {
            matches!(
                self.visible_value(ctx, name, self.loc(node)).0,
                Some(super::LexicalDeclaration::NonValue(
                    super::NonValueName::Typedef { read: Some(_) }
                ))
            )
        })
    }

    /// Resolve the whole operand of a type query (§20.6, §20.7) in this
    /// instance, including any packed dimensions following a typedef name.
    fn query_type_argument(&mut self, ctx: Ctx, name: &str, arg: &ast::Arg) -> ExprId {
        let node = arg.syntax();
        let loc = self.loc(node);
        match self.expression_query(ctx, &[], node, |evaluator| {
            evaluator.type_or_expression(arg).ty
        }) {
            // A failed declaration already has a diagnostic at its source.
            Ok(DataType::Error) => {}
            Ok(ty) => {
                if let Some(ty) = plan::elaborated_type(&ty) {
                    let id = self.builder.add_type(ty);
                    return self.builder.add_expr(Expr {
                        kind: ExprKind::Const(Const::Type(id)),
                        loc,
                    });
                }
                self.unsupported(
                    Section::Typing,
                    loc,
                    &format!("a `${name}` operand of a type the design cannot represent"),
                );
            }
            Err(diagnostics) => {
                for diagnostic in diagnostics {
                    self.report(diagnostic);
                }
            }
        }
        self.unread_expr(loc)
    }

    /// An argument a call of a system task or function leaves out,
    /// written at `loc`.
    fn omitted_argument(&mut self, loc: Loc) -> ExprId {
        self.builder.add_expr(Expr {
            kind: ExprKind::Omitted,
            loc,
        })
    }

    /// Lower a system call with or without parentheses. An invalid call
    /// context gets a single diagnostic before its signature is checked.
    fn system_call(
        &mut self,
        ctx: Ctx,
        identifier: &str,
        list: Option<ast::ArgList>,
        loc: Loc,
        site: CallSite,
    ) -> ExprId {
        let name = identifier.strip_prefix('$').expect("a system identifier");
        let args = self.system_actuals(ctx, name, list);
        let task_error = match site {
            CallSite::Statement => None,
            _ => crate::body_rules::system_task_in_expression(identifier),
        };
        if site == CallSite::Statement && is_timing_check(name) {
            self.error(
                Code::TimingCheck,
                loc,
                format!(
                    "`${name}` is a system timing check and is written in a specify block alone, \
                     not as a statement (IEEE 1364-2005 clause 15; IEEE 1800 §31.2, A.7.5.1)"
                ),
            );
        } else if let Some(message) = task_error {
            self.refuse_call(loc, message);
        } else {
            self.check_bit_query_operand(ctx, name, &args);
            self.check_system_arguments(name, &args, loc);
        }
        let callee = match (name, site) {
            ("cast", CallSite::Statement) => Callee::Cast(CastForm::Task),
            ("cast", _) => Callee::Cast(CastForm::Function),
            _ => Callee::System(name.to_owned()),
        };
        self.builder.add_expr(Expr {
            kind: ExprKind::Call {
                callee,
                args: args.into_boxed_slice(),
            },
            loc,
        })
    }

    fn check_system_arguments(&mut self, name: &str, args: &[ExprId], loc: Loc) {
        let arity = match name {
            "countdrivers" => Some(1..=6), // net followed by up to five outputs
            "fread" => Some(2..=4),        // start, count (IEEE 1364-2005 §17.2.4.4)
            "past" => Some(1..=4),         // ticks, gating expression, clock (IEEE 1800 §16.9.3)
            "sdf_annotate" => Some(1..=7), // module through scale type (IEEE 1800 §32.9)
            _ => None,
        };
        if let Some(range) = &arity {
            let (min, max) = (*range.start(), *range.end());
            if args.len() < min {
                self.error(
                    Code::Call,
                    loc,
                    format!(
                        "`${name}` takes {min} to {max} arguments, found {}",
                        args.len()
                    ),
                );
                return;
            }
            if let Some(&extra) = args.get(max) {
                self.error(
                    Code::Call,
                    self.design().expr(extra).loc,
                    format!("`${name}` takes at most {max} arguments"),
                );
                return;
            }
        }
        for (position, &arg) in args.iter().enumerate() {
            let arg = self.design().expr(arg);
            if arg.kind != ExprKind::Omitted {
                continue;
            }
            let allowed = match &arity {
                // Every output actually supplied to $countdrivers needs a variable.
                Some(range) => name != "countdrivers" && position >= *range.start(),
                None => allows_omission(name, position),
            };
            if !allowed {
                let what = if is_system_task(name) {
                    "task"
                } else {
                    "function"
                };
                self.error(
                    Code::Call,
                    arg.loc,
                    format!("an argument of the system {what} `${name}` cannot be left out"),
                );
                return;
            }
        }
    }

    /// Whether an expression holds a call of a system task, or of a system
    /// timing check, which the lowering of the call reported.
    pub(super) fn calls_a_system_task(&self, expr: ExprId) -> bool {
        self.design().walk_expr(expr).any(|expr| {
            matches!(
                &expr.kind,
                ExprKind::Call { callee: Callee::System(name), .. } if returns_no_value(name)
            )
        })
    }

    /// An argument of a system task or function; `position` is its place
    /// in the call, from 0.
    fn system_call_argument(
        &mut self,
        ctx: Ctx,
        name: &str,
        written: &Written,
        position: usize,
    ) -> ExprId {
        // A data query reads the type of its first operand, so even a
        // constant query can name a hierarchical operand (IEEE 1800 §20.6, §20.7).
        let ctx = if position == 0
            && queries_type(name)
            && matches!(ctx.names, HierarchicalNames::Refused(_))
        {
            ctx.with_names(HierarchicalNames::Read)
        } else {
            ctx
        };
        if takes_a_scope(name, position) {
            if let Some(node) = written.node().filter(|node| node.kind() == PATH_EXPR) {
                let expr = self.argument_name(ctx, node);
                self.pass_reference(expr);
                return expr;
            }
        }
        let expr = self.written(ctx, written);
        // An argument of a system task or function is a value the task
        // reads (IEEE 1800 A.2.2.2); a string literal carries no node. The
        // condition of a timing check compares named events as the check
        // reads them, apart from the typing layer.
        if let Some(node) = written.node().filter(|_| !ctx.specify_block()) {
            self.check_value(ctx, node, expr, None, Code::Assignment);
        }
        if writes_argument(name, position) {
            self.check_writable_target(expr);
        }
        let message = match (name, position) {
            ("cast", 0) => "the first argument of `$cast` must be a writable variable",
            ("value$plusargs", 1) => {
                "the second argument of `$value$plusargs` must be a writable variable"
            }
            _ => return expr,
        };
        if self.awaits_type(expr) {
            self.check_system_destination_later(ctx, expr, message);
        } else {
            self.check_system_destination(expr, message);
        }
        expr
    }

    /// `$cast` and `$value$plusargs` write to a variable (IEEE 1800 §6.24.2,
    /// §21.6). A select writes its base; its indices are only read.
    pub(super) fn check_system_destination(&mut self, destination: ExprId, message: &str) {
        match self.design().expr(self.select_base(destination)).kind {
            ExprKind::Unsupported => return,
            ExprKind::Ref(id)
                if self.design().object(id).kind == ObjKind::Var
                    && !self.loop_variables.contains(&id)
                    && !self.const_ref_formals.contains(&id) =>
            {
                self.check_select_dimensions(destination);
                return;
            }
            _ => {}
        }
        self.refuse_call(self.design().expr(destination).loc, message.to_owned());
    }

    /// The name an argument that can name a scope is. A name of several
    /// parts is a hierarchical name, and one that stands for a scope of the
    /// design is held for the resolution as one is, as `$dumpvars(0, top)`,
    /// `$dumpvars(0, u)`, `$dumpvars(0, blk)` and `$dumpvars(0, tk)` are
    /// (IEEE 1364-2005 §17.1.1.2, §12.5; IEEE 1800 §21.7.1.2, §23.6). Any
    /// other name is read as a name of an expression is.
    fn argument_name(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let path = ast::PathExpr::from_syntax(node.clone());
        let loc = self.loc(node);
        let segments: Vec<String> = path.segments().collect();
        let a_scope = match segments.as_slice() {
            _ if segments.len() > 1 => true,
            [name] if !path.is_system() => match self.visible_declaration(ctx, name, loc) {
                (Some(super::LexicalDeclaration::NonValue(kind)), _) => match kind {
                    super::NonValueName::Instance(_)
                    | super::NonValueName::Block(_)
                    | super::NonValueName::GenerateBlock(_) => true,
                    super::NonValueName::Subroutine(id) => {
                        self.design().subroutine(id).kind == SubroutineKind::Task
                    }
                    super::NonValueName::Genvar(_)
                    | super::NonValueName::LocalDefinition(_)
                    | super::NonValueName::Clocking(_)
                    | super::NonValueName::Typedef { .. } => false,
                },
                (None, None) => self.is_module_scope(ctx, name),
                _ => false,
            },
            _ => false,
        };
        if a_scope {
            self.scope_name(ctx, node, loc)
        } else {
            self.lower_expr(ctx, node)
        }
    }

    /// A string or array of strings is a dynamically sized bit-stream
    /// (IEEE 1800-2017 §6.24.3, §20.9). Report a reference to such an
    /// operand in a process expression as unsupported: the lowering reads no
    /// bit-stream of a string, where a constant expression reads it through
    /// the typing layer's evaluator.
    fn check_bit_query_operand(&mut self, ctx: Ctx, name: &str, args: &[ExprId]) {
        if BitQuery::from_name(name).is_none() && name != "countbits" {
            return;
        }
        let Some(operand) = args.first() else {
            return;
        };
        if self.is_reference(*operand) {
            self.check_bit_query_later(ctx, name, *operand);
        } else {
            self.check_string_operand(name, *operand);
        }
    }

    pub(super) fn check_string_operand(&mut self, name: &str, operand: ExprId) {
        let expr = self.design().expr(operand);
        let ExprKind::Ref(object) = expr.kind else {
            return;
        };
        let ty = self.design().r#type(self.design().object(object).ty);
        if ty.element == Element::String {
            let loc = expr.loc;
            self.unsupported(Section::Typing, loc, &dynamic_bit_stream_operand(name));
        }
    }

    // ---- literals -------------------------------------------------------

    /// A string literal, read by the one reader of its escape sequences
    /// (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9.2). An escape the standard
    /// does not define is reported at its backslash and holds the character
    /// after it.
    pub(super) fn string_const(&mut self, token: &SyntaxToken) -> ExprId {
        let loc = self.token_loc(token);
        let read = iapyx_syntax::string::unescape(token.text());
        for undefined in &read.undefined {
            self.error(
                Code::Literal,
                // The backslash.
                Loc {
                    start: loc.start + undefined.offset,
                    ..loc
                },
                undefined.message(),
            );
        }
        self.builder.add_expr(Expr {
            kind: ExprKind::Const(Const::Str(read.bytes)),
            loc,
        })
    }

    /// The value of a number literal (IEEE 1364-2005 §2.5). A literal
    /// that cannot be read as written is reported and reads as zero.
    pub(super) fn number(&mut self, node: &SyntaxNode) -> Const {
        let loc = self.loc(node);
        let tokens: Vec<SyntaxToken> = node
            .descendant_tokens()
            .filter(|token| !token.is_trivia())
            .collect();
        let real = tokens.iter().find(|token| token.kind() == REAL_NUMBER);
        let unit = tokens.iter().find(|token| token.kind() == TIME_UNIT);
        let unbased = tokens.iter().find(|token| token.kind() == UNBASED);
        if let Some(unit) = unit {
            // A time literal, `1ns` or `2.1ms` (IEEE 1800 §5.8).
            let number = tokens
                .iter()
                .find(|token| matches!(token.kind(), INT_NUMBER | REAL_NUMBER));
            let value =
                number.and_then(|number| number.text().replace('_', "").parse::<f64>().ok());
            return match (value, TimeUnit::parse(unit.text())) {
                (Some(value), Some(unit)) => Const::Time { value, unit },
                _ => {
                    self.error(
                        Code::Literal,
                        loc,
                        "a time literal that cannot be read".to_owned(),
                    );
                    Const::Time {
                        value: 0.0,
                        unit: TimeUnit::S,
                    }
                }
            };
        }
        if let Some(real) = real {
            let value: f64 = real.text().replace('_', "").parse().unwrap_or_else(|_| {
                self.error(
                    Code::Literal,
                    loc,
                    format!("`{}` is not a real number", real.text()),
                );
                0.0
            });
            return Const::Real(value);
        }
        if let Some(unbased) = unbased {
            let bit = match unbased
                .text()
                .trim_start_matches('\'')
                .to_ascii_lowercase()
                .as_str()
            {
                "1" => Bit::One,
                "x" => Bit::X,
                "z" => Bit::Z,
                _ => Bit::Zero,
            };
            return Const::Fill(bit);
        }
        // An integer literal, sized or unsized, is read by the typing
        // layer's reader, as the constant evaluators read it, so a net
        // declaration assignment and a process expression hold what a
        // parameter holds and refuse what it refuses: an unsized decimal
        // is 32 signed bits whatever its value (IEEE 1364-2005 §5.4.1,
        // Table 5-22; IEEE 1800 §5.7.1), and a based number takes its
        // size, its base and its digits (IEEE 1364-2005 §2.5.1).
        match literal::integral_number(&ast::Number::from_syntax(node.clone())) {
            Ok(read) => {
                if read.truncated {
                    let mut warning = Diagnostic::error(
                        Code::Literal,
                        loc,
                        "the literal has more digits than its size keeps".to_owned(),
                    );
                    warning.severity = Severity::Warning;
                    self.report(warning);
                }
                Const::Int {
                    value: read.value,
                    signed: read.sign == Sign::Signed,
                }
            }
            Err(error) => {
                // The zero a refused literal reads as has no bits when its
                // size is zero, the widest a value may have when it is
                // wider than that, and the 32 bits of an unsized number
                // otherwise.
                let (message, width) = match error {
                    LiteralError::ZeroSize => ("an integer literal has size zero".to_owned(), 0),
                    LiteralError::TooWide(_) | LiteralError::BadSize(_) => (
                        format!("an integer literal of more than {MAX_WIDTH} bits"),
                        MAX_WIDTH,
                    ),
                    LiteralError::BadDigit
                    | LiteralError::ExtraUnknown
                    | LiteralError::BadBase(_) => (error.message(), 32),
                };
                self.error(Code::Literal, loc, message);
                Const::Int {
                    value: Vec4::zero(width),
                    signed: false,
                }
            }
        }
    }

    // ---- assignment types ----------------------------------------------

    /// The declared type of an object as the typing layer reads it.
    pub(crate) fn object_type(&self, object: ObjectId) -> DataType {
        plan::data_type(self.design().r#type(self.design().object(object).ty))
    }

    /// The variable that holds a function's declared result, if any.
    pub(super) fn function_result(&self, id: SubroutineId) -> Option<ObjectId> {
        match self.design().subroutine(id).kind {
            SubroutineKind::Function { returns } => returns,
            SubroutineKind::Task => None,
        }
    }

    /// The type of the expression a clocking block samples or drives: what
    /// the typing layer read of an explicit binding, else what lowering
    /// holds of it.
    pub(super) fn bound_type(&self, bound: ExprId) -> Option<DataType> {
        let typed = self.clocking_types.get(&bound).cloned();
        typed.or_else(|| self.stored_type(bound))
    }

    /// The type a lowered expression holds where lowering knows it: the
    /// declared type of an object or function result, the element an index
    /// of an unpacked array names, or the elements a slice of a fixed-size
    /// array takes (IEEE 1800 §7.6). A chain of selects is read from its
    /// name outwards, without a frame per select.
    pub(crate) fn stored_type(&self, expr: ExprId) -> Option<DataType> {
        let (base, selects) = self.base_and_selects(expr);
        let mut stored = match &self.design().expr(base).kind {
            // A clockvar has the type of the expression its block samples
            // or drives.
            ExprKind::Clockvar(var) => self
                .design()
                .clocking_signal(*var)
                .bound()
                .and_then(|bound| self.bound_type(bound)),
            ExprKind::Ref(id) => Some(self.object_type(*id)),
            ExprKind::Call {
                callee: Callee::Function(id),
                ..
            } => Some(self.object_type(self.function_result(*id)?)),
            _ => None,
        };
        for select in selects {
            stored = self.selected_type(stored?, select);
        }
        stored
    }

    /// The unselected expression and its selects, from the base outwards.
    fn base_and_selects(&self, expr: ExprId) -> (ExprId, impl Iterator<Item = &Select>) {
        let mut selects = Vec::new();
        let mut base = expr;
        while let ExprKind::Select {
            base: inner,
            select,
        } = &self.design().expr(base).kind
        {
            selects.push(select);
            base = *inner;
        }
        (base, selects.into_iter().rev())
    }

    /// The type a select of a value of the unpacked array type `stored`
    /// holds: an element, or the elements a slice of a fixed-size array
    /// takes (IEEE 1800 §7.6).
    fn selected_type(&self, stored: DataType, select: &Select) -> Option<DataType> {
        let DataType::Array(mut array) = stored else {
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

    /// Whether the expression is written in braces, or a branch or a corner
    /// of it is, which takes the target the whole does (IEEE 1800 §10.8).
    pub(super) fn is_concatenation(&self, expr: ExprId) -> bool {
        match &self.design().expr(expr).kind {
            ExprKind::Concat(_) | ExprKind::Replicate { .. } => true,
            ExprKind::Conditional {
                then, otherwise, ..
            } => self.is_concatenation(*then) || self.is_concatenation(*otherwise),
            ExprKind::MinTypMax { min, typ, max } => [min, typ, max]
                .into_iter()
                .any(|corner| self.is_concatenation(*corner)),
            _ => false,
        }
    }

    /// Whether an error was reported inside `loc`, held back for a call or
    /// not.
    pub(super) fn reported_in(&self, loc: Loc) -> bool {
        self.errors_in(loc).next().is_some()
    }

    /// [`Self::reported_in`] apart from a reversed part select lowering
    /// reported ([`Self::refuse_reversed_part_select`]): that one is the
    /// typing layer's own finding in the value of an assignment, at the same
    /// place, so it is neither reported again from there nor a reason to
    /// hold back the rest of what the layer found.
    pub(super) fn reported_in_apart_from_selects(&self, loc: Loc) -> bool {
        self.errors_in(loc)
            .any(|diagnostic| !self.is_reversed_part_select(diagnostic))
    }

    /// The errors reported inside `loc`, with those held back for a call.
    fn errors_in(&self, loc: Loc) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .chain(self.deferring.iter().flatten())
            .filter(move |diagnostic| {
                diagnostic.severity == Severity::Error
                    && diagnostic.loc.is_some_and(|at| loc.contains(at))
            })
    }

    /// Whether lowering reported an error inside `loc`, held back for a call
    /// or not. What the typing layer found in an expression read as a value
    /// ([`Self::report_in_value`]) is not lowering's: a value typed as one
    /// is read again by the check of the assignment it stands in, which
    /// finds that error again and what stands beside it.
    pub(super) fn reported_by_lowering_in(&self, loc: Loc) -> bool {
        self.errors_in(loc).any(|diagnostic| {
            !self.is_reversed_part_select(diagnostic)
                && !diagnostic
                    .loc
                    .is_some_and(|at| self.typed_errors.contains(&at))
        })
    }

    /// Whether `diagnostic` is a reversed part select lowering reported.
    fn is_reversed_part_select(&self, diagnostic: &Diagnostic) -> bool {
        diagnostic
            .loc
            .is_some_and(|at| self.reversed_part_selects.contains(&at))
    }

    /// Read the target type from lowering and the value type from the
    /// evaluator in the scope of the assignment (IEEE 1800 §6.22, §7.6).
    /// The evaluator also finds errors inside the value, independently
    /// of whether the two types can be compared.
    pub(super) fn check_assignment_type(
        &mut self,
        ctx: Ctx,
        kind: AssignmentKind,
        lhs: ExprId,
        value: &SyntaxNode,
        rhs: ExprId,
    ) {
        if matches!(self.design().expr(rhs).kind, ExprKind::Unsupported) && !self.is_reference(rhs)
        {
            return;
        }
        let Some(target) = self.assignment_target_type(lhs) else {
            return;
        };
        let loc = self.loc(value);
        // The braces give the elements of an unpacked array (§10.10), which
        // the lowered concatenation of bits does not hold.
        let concatenation = self.is_concatenation(rhs);
        if matches!(target, Typed::Known(DataType::Array(_))) && concatenation {
            self.unsupported(
                Section::SvAssignments,
                loc,
                "an unpacked array concatenation",
            );
            return;
        }
        // A target named through a hierarchy is known once its path
        // resolves. Until then nothing says whether an array takes the empty
        // braces of the value, so the check that waits decides it.
        let pending = concatenation && matches!(target, Typed::Awaited(_));
        let mut braces = Braces {
            concatenation,
            ..Braces::default()
        };
        if pending && !self.reported_by_lowering_in(loc) {
            braces.empty = Evaluator::empty_braces_of(value)
                .map(|node| self.loc(&node))
                .collect();
        }
        // Lowering reads a long chain of operators iteratively (§11.3.2),
        // and the evaluator stops at its depth limit. The operands of a
        // net's value are then typed one by one, so that the limit alone
        // rejects nothing and an error in an operand is still found.
        // A hierarchical name hides what stands beside it from either read,
        // so both leave the value to be read again once the name resolves.
        let (queried, retype) = self.type_value(
            ctx,
            value,
            rhs,
            if pending {
                Read::BeforeTarget
            } else {
                Read::Alone
            },
            kind == AssignmentKind::Net,
            Code::Assignment,
        );
        // Do not compare a type recovered from an invalid select.
        let source = queried.ok().or_else(|| {
            let ty = self.stored_type(rhs)?;
            (!self.reported_in_apart_from_selects(loc)).then_some(ty)
        });
        let source = if self.awaits_type(rhs) {
            Some(Typed::Awaited(rhs))
        } else if source.is_none() && self.is_operator_value(rhs) {
            Some(Typed::Operator)
        } else {
            source.map(Typed::Known)
        };
        self.finish_assignment(ctx, target, source, braces, value, retype);
    }

    /// Reads the type of `value`, lowered as `expr`, through the typing
    /// layer in the scope of `ctx`, and reports what the layer finds in the
    /// value, under `code`. `read` says whether the value stands on its own,
    /// as the source of an assignment to a target of a known type (§10.10),
    /// or as one whose target has yet to resolve (§10.8). With
    /// `operands_at_limit`, a value that stops at the evaluator's depth
    /// limit has its operands typed one by one, so that the limit alone
    /// rejects nothing and an error in an operand is still found; without
    /// it, what the layer reports of the whole value stands. Lowering
    /// reports an unknown name or an unread construct itself, so the layer's
    /// findings are reported only where lowering reported no error. A
    /// hierarchical name hides what stands beside it from the read, so the
    /// second half of the result is what it takes to type the value again
    /// once the name resolves.
    fn type_value(
        &mut self,
        ctx: Ctx,
        value: &SyntaxNode,
        expr: ExprId,
        read: Read<'_>,
        operands_at_limit: bool,
        code: Code,
    ) -> (Result<DataType, Vec<Diagnostic>>, Option<Retype>) {
        let loc = self.loc(value);
        let lowered = self.lowered();
        let constant = matches!(read, Read::Constant);
        let mut depth_limited = false;
        let queried = self.with_expression_site(ctx, loc, |site| {
            plan::query_expression_resolved(
                self.hierarchy,
                ctx.plan_scope,
                site,
                lowered,
                |evaluator| {
                    let ty = read.of(evaluator, value);
                    depth_limited = evaluator.depth_limited();
                    ty
                },
            )
        });
        let by_operand = operands_at_limit && is_operation(value);
        let mut retype = None;
        if depth_limited && by_operand {
            if !self.reported_by_lowering_in(loc) {
                retype = self.retype_assignment(ctx, expr, value, by_operand);
            }
            let (found, aggregates) = self.type_operands(ctx, value, loc, lowered, &read);
            self.report_in_value(loc, &found, code);
            if constant {
                self.check_callees_later(ctx, loc, &found, code);
            }
            for aggregate in aggregates {
                self.report(aggregate);
            }
        } else if let Err(found) = &queried {
            // The evaluator types fixed slices and checks the other
            // operands alongside them.
            if !self.reported_by_lowering_in(loc) {
                self.report_in_value(loc, found, code);
                if constant {
                    self.check_callees_later(ctx, loc, found, code);
                }
                // A fallback type, such as a function's return type, says
                // nothing about operands the query could not reach.
                if !depth_limited {
                    retype = self.retype_assignment(ctx, expr, value, by_operand);
                }
            }
        }
        (queried, retype)
    }

    /// Types an expression of a process that a rule of the language reads
    /// as a value, and reports what the typing layer finds in it, as
    /// [`Self::check_assignment_type`] reads the value of an assignment: a
    /// condition, a count, a delay, an argument, a connection or the operand
    /// of an operator assignment. `target` is the type the expression is the
    /// source of an assignment to, which decides what empty braces are (IEEE
    /// 1800 §10.8, §10.10); `None` reads the expression on its own. What
    /// the layer finds is reported under `code`. A hierarchical name inside
    /// the expression hides what stands beside it from the first read, so
    /// the expression is typed again once the name resolves.
    pub(super) fn check_value(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        lowered: ExprId,
        target: Option<&DataType>,
        code: Code,
    ) {
        let read = target.map_or(Read::Alone, Read::In);
        self.check_read(ctx, node, lowered, read, code);
    }

    /// Reads a bound of a part-select of a destination, or the width of an
    /// indexed one, as the constant expression it shall be (IEEE 1800-2017
    /// §11.5.1), and reports what the typing layer finds in it, as that
    /// layer reads the same select in a value: a variable is an error where
    /// its value is read, inside a call too, and `$bits` of one is not.
    fn check_constant_bound(&mut self, ctx: Ctx, node: &SyntaxNode, lowered: ExprId) {
        self.check_read(ctx, node, lowered, Read::Constant, Code::Range);
    }

    fn check_read(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        lowered: ExprId,
        read: Read<'_>,
        code: Code,
    ) {
        if matches!(self.design().expr(lowered).kind, ExprKind::Unsupported)
            && !self.is_reference(lowered)
        {
            return;
        }
        let constant = matches!(read, Read::Constant);
        let target = match read {
            Read::In(target) => Some(target.clone()),
            _ => None,
        };
        let (_, retype) = self.type_value(ctx, node, lowered, read, true, code);
        let retype = retype.or_else(|| self.retype_later(ctx, lowered, node));
        if let Some(retype) = retype {
            self.check_later(
                ctx,
                Check::Value {
                    retype,
                    target,
                    constant,
                    code,
                },
            );
        }
    }

    /// Lowers an expression of a process that a rule of the language reads
    /// as a value on its own, and types it ([`Self::check_value`]).
    pub(super) fn lower_value(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let expr = self.lower_expr(ctx, node);
        self.check_value(ctx, node, expr, None, Code::Assignment);
        expr
    }

    /// Reports each `real` operand of a concatenation that is assigned to,
    /// at the operand (IEEE 1800 §11.4.12). The operands are read one by
    /// one: what one of them is does not wait for the others. A
    /// hierarchical name is checked once it resolves. Braces with no
    /// operand in them are no destination any target takes: an unpacked
    /// array concatenation is not elaborated, and a vector concatenation
    /// has at least one operand (§10.10, §11.4.12; Annex A.8.5).
    pub(super) fn check_concatenation_target(&mut self, ctx: Ctx, lhs: ExprId) {
        let ExprKind::Concat(parts) = &self.design().expr(lhs).kind else {
            return;
        };
        if parts.is_empty() {
            let loc = self.design().expr(lhs).loc;
            self.error(Code::Assignment, loc, EMPTY_BRACES.to_owned());
            return;
        }
        let mut pending: Vec<ExprId> = parts.iter().rev().copied().collect();
        while let Some(part) = pending.pop() {
            match &self.design().expr(part).kind {
                ExprKind::Concat(parts) if parts.is_empty() => {
                    let loc = self.design().expr(part).loc;
                    self.error(Code::Assignment, loc, EMPTY_BRACES.to_owned());
                }
                ExprKind::Concat(parts) => pending.extend(parts.iter().rev().copied()),
                _ if self.awaits_type(part) => self.check_later(ctx, Check::TargetOperand(part)),
                _ => self.check_target_operand(part),
            }
        }
    }

    /// A real operand invalidates a concatenation even if it names a net.
    pub(super) fn real_target_operand(&self, operand: ExprId) -> Option<DataType> {
        self.stored_type(operand).filter(DataType::is_real)
    }

    /// Reports the operand of a concatenation target if it is a `real`.
    pub(super) fn check_target_operand(&mut self, operand: ExprId) {
        if let Some(ty) = self.real_target_operand(operand) {
            let loc = self.design().expr(operand).loc;
            self.error(
                Code::Assignment,
                loc,
                format!("an operand of a concatenation shall be integral, and this is a {ty}"),
            );
        }
    }

    /// Reports errors inside the value at `loc`, under `code`: what a rule
    /// of the language finds in an expression it reads, reported as that
    /// rule's. A later query can reach new operands as well as old ones, and
    /// a rule can read a value inside the value another reads, an argument
    /// in an index: what an earlier read reported stands, under its code.
    pub(super) fn report_in_value(&mut self, loc: Loc, found: &[Diagnostic], code: Code) {
        for diagnostic in found {
            // A call the evaluator reads as a constant function reports what
            // the callee declares; that is the callee's, where the callee
            // stands.
            if diagnostic.code == Code::Unsupported
                || self.reads_reference_at(diagnostic.loc)
                || self.is_reversed_part_select(diagnostic)
            {
                continue;
            }
            if let Some(at) = diagnostic.loc.filter(|at| loc.contains(*at)) {
                self.typed_errors.insert(at);
                if !self.reports_already(at, &diagnostic.message) {
                    self.error(code, at, diagnostic.message.clone());
                }
            }
        }
    }

    /// Holds what [`Self::report_callees`] reports until every body is
    /// lowered.
    fn check_callees_later(&mut self, ctx: Ctx, value: Loc, found: &[Diagnostic], code: Code) {
        let outside =
            |diagnostic: &&Diagnostic| diagnostic.loc.is_some_and(|at| !value.contains(at));
        let found: Vec<_> = found.iter().filter(outside).cloned().collect();
        if !found.is_empty() {
            self.check_later(ctx, Check::Callees { value, found, code });
        }
    }

    /// Reports, under `code`, what the constant read of `value` found in the
    /// bodies of the functions it calls. A body can be legal for a call at
    /// run time and still be no constant function (IEEE 1800-2017 §13.4.3),
    /// and only such a read says so. What lowering reported at the same
    /// place of a body stands, so every body is lowered before this. The
    /// depth limit alone rejects nothing.
    pub(super) fn report_callees(&mut self, value: Loc, found: Vec<Diagnostic>, code: Code) {
        for diagnostic in found {
            let Some(at) = diagnostic.loc.filter(|at| !value.contains(*at)) else {
                continue;
            };
            if diagnostic.code != Code::Unsupported
                && !Evaluator::is_depth_error(&diagnostic.message)
                && !self.reported_around_or_in(Some(at))
            {
                self.error(code, at, diagnostic.message);
            }
        }
    }

    /// Whether an error at `at` says `message` under any code, among what
    /// is reported or what is held back with the subroutine being lowered.
    /// What is held for another subroutine may never be reported.
    fn reports_already(&self, at: Loc, message: &str) -> bool {
        self.diagnostics
            .iter()
            .chain(self.deferring.iter().flatten())
            .any(|prior| {
                prior.severity == Severity::Error
                    && prior.loc == Some(at)
                    && prior.message == message
            })
    }

    /// Types each operand of a chain of operators on its own, without a
    /// frame per operator. Gives what the evaluator finds in them, and the
    /// errors of the unpacked aggregates among them: one is no operand of an
    /// operator other than an equality (§11.2.2). The resolved names of
    /// `lowered` are in the order of the source. Before its target resolves,
    /// the empty braces that target reaches through the results of `?:` are
    /// left to the check that waits (§10.8). The operands of a constant are
    /// read as constant, as far as the evaluator reads them so within its
    /// limit ([`OperandUse`]).
    pub(super) fn type_operands(
        &self,
        ctx: Ctx,
        value: &SyntaxNode,
        loc: Loc,
        lowered: plan::Lowered<'_>,
        read: &Read<'_>,
    ) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
        let constant = matches!(read, Read::Constant);
        let mut operands = Vec::new();
        let mut guards: Vec<Guard> = Vec::new();
        let mut pending = vec![Operand {
            node: value.clone(),
            numeric: false,
            before_target: matches!(read, Read::BeforeTarget),
            guard: None,
        }];
        while let Some(operand) = pending.pop() {
            if !is_grouping(&operand.node) && !is_operation(&operand.node) {
                operands.push(operand);
                continue;
            }
            let Operand {
                node,
                numeric,
                before_target,
                guard,
            } = operand;
            let logical = node.kind() == BINARY_EXPR
                && matches!(
                    ast::BinaryExpr::from_syntax(node.clone()).op(),
                    Some("&&" | "||" | "->")
                );
            let numeric_operands = match node.kind() {
                UNARY_EXPR => Some(true),
                BINARY_EXPR => Some(!matches!(
                    ast::BinaryExpr::from_syntax(node.clone()).op(),
                    Some("==" | "!=" | "===" | "!==" | "==?" | "!=?")
                )),
                _ => None,
            };
            let from = pending.len();
            let mut condition_node = None;
            // A string literal is a token. It has no type to check here, and
            // it still holds its place among the operands.
            for (position, child) in written_operands(&node).into_iter().enumerate() {
                let Node(child) = child else {
                    continue;
                };
                // The condition of `?:` is numeric, and its two values are
                // what the whole expression is. They alone take its target.
                let condition = node.kind() == CONDITIONAL_EXPR && position == 0;
                if condition {
                    condition_node = Some(child.clone());
                }
                let arm = condition_node
                    .clone()
                    .filter(|_| !condition)
                    .map(|condition| (condition, position == 1));
                let guard = if constant && (arm.is_some() || logical && position > 0) {
                    guards.push(Guard { outer: guard, arm });
                    Some(guards.len() - 1)
                } else {
                    guard
                };
                pending.push(Operand {
                    node: child,
                    numeric: numeric_operands.unwrap_or(condition || numeric),
                    before_target: before_target && numeric_operands.is_none() && !condition,
                    guard,
                });
            }
            // Diagnostics come in the order of the source.
            pending[from..].reverse();
        }
        let mut types = Vec::new();
        let queried = self.with_expression_site(ctx, loc, |site| {
            plan::query_expression_resolved(
                self.hierarchy,
                ctx.plan_scope,
                site,
                lowered,
                |evaluator| {
                    // An operand reads the names inside it alone, so a long
                    // chain of names does not search all of them for each.
                    let hierarchical = evaluator.hierarchical;
                    let before =
                        |at| hierarchical.partition_point(|(name, _)| name.text_range().start < at);
                    // An outer guard comes before those inside it.
                    let mut uses: Vec<OperandUse> = Vec::with_capacity(guards.len());
                    for Guard { outer, arm } in &guards {
                        let outer = outer.map_or(OperandUse::Evaluated, |outer| uses[outer]);
                        uses.push(match arm {
                            _ if outer == OperandUse::Untaken => outer,
                            None => OperandUse::Skipped,
                            Some((condition, then)) => match evaluator.condition_truth(condition) {
                                Some(truth) if truth == *then => outer,
                                Some(_) => OperandUse::Untaken,
                                None => OperandUse::Skipped,
                            },
                        });
                    }
                    for operand in &operands {
                        let node = &operand.node;
                        let range = node.text_range();
                        evaluator.hierarchical =
                            &hierarchical[before(range.start)..before(range.end)];
                        types.push(if constant {
                            let used = operand
                                .guard
                                .map_or(OperandUse::Evaluated, |guard| uses[guard]);
                            evaluator.check_constant_operand(node, used)
                        } else if operand.before_target {
                            evaluator.type_before_target(node)
                        } else {
                            evaluator.type_of(node)
                        });
                    }
                },
            )
        });
        let aggregates = operands
            .iter()
            .zip(types)
            .filter(|(operand, ty)| operand.numeric && ty.is_aggregate())
            .map(|(Operand { node, .. }, ty)| {
                Diagnostic::error(
                    Code::Assignment,
                    self.loc(node),
                    format!(
                        "`{}` is a value of type `{ty}`, which no numeric operator takes",
                        node.text()
                    ),
                )
            })
            .collect();
        (queried.err().unwrap_or_default(), aggregates)
    }

    /// Whether the value is what an operator gives, or a branch of it is:
    /// never an unpacked aggregate (§11.3), whatever its operands are.
    fn is_operator_value(&self, expr: ExprId) -> bool {
        let mut pending = vec![expr];
        while let Some(expr) = pending.pop() {
            match &self.design().expr(expr).kind {
                ExprKind::Unary { .. } | ExprKind::Binary { .. } => return true,
                ExprKind::Conditional {
                    then, otherwise, ..
                } => pending.extend([*then, *otherwise]),
                _ => {}
            }
        }
        false
    }

    /// The target type used for assignment compatibility. A concatenation of
    /// integral operands is packed, one of string operands is a string, and
    /// one of both asks of a value what each asks (IEEE 1800 §6.16, §11.4.12).
    /// A hierarchical operand can decide which rule applies only after its
    /// name resolves.
    pub(super) fn assignment_target_type(&self, expr: ExprId) -> Option<Typed> {
        let (base, selects) = self.base_and_selects(expr);
        let mut target = match &self.design().expr(base).kind {
            ExprKind::Concat(parts) => {
                let (mut packed, mut string) = (false, false);
                for &part in parts.iter() {
                    match self.assignment_target_type(part) {
                        Some(Typed::Known(DataType::String)) => string = true,
                        Some(Typed::Packed) => packed = true,
                        Some(Typed::Mixed) => (packed, string) = (true, true),
                        Some(Typed::Awaited(_)) => return Some(Typed::Awaited(expr)),
                        // Nothing says what a name that leads nowhere would
                        // have made the braces.
                        None | Some(Typed::Unknown) => return Some(Typed::Unknown),
                        // Braces around any other operand stay packed, so
                        // that the value is still queried and compared.
                        Some(Typed::Known(ty)) if ty.is_aggregate() => {
                            return Some(Typed::Packed);
                        }
                        Some(Typed::Known(ty)) => packed |= ty.is_integral(),
                        Some(Typed::Operator) => {}
                    }
                }
                match (packed, string) {
                    (true, true) => Typed::Mixed,
                    (false, true) => Typed::Known(DataType::String),
                    _ => Typed::Packed,
                }
            }
            _ if self.is_reference(base) => return Some(Typed::Awaited(expr)),
            _ => Typed::Known(self.stored_type(base)?),
        };
        for select in selects {
            let Typed::Known(ty) = target else { break };
            target = match ty {
                DataType::Array(array) if matches!(select, Select::Bit(_)) => {
                    Typed::Known(array.element_type())
                }
                ty if !ty.is_aggregate() => Typed::Packed,
                ty => Typed::Known(self.selected_type(ty, select)?),
            };
        }
        (!matches!(target, Typed::Known(DataType::Error))).then_some(target)
    }

    /// Reports a value that is not assignment-compatible with its target,
    /// from what is known of both.
    pub(super) fn compare_assigned(
        &mut self,
        target: &Typed,
        source: &Typed,
        loc: Loc,
        value: &str,
    ) {
        match (target, source) {
            (Typed::Known(target), Typed::Known(source)) => {
                self.compare_assignment_types(target, source, loc, value);
            }
            (Typed::Packed, Typed::Known(source))
                if source.is_aggregate() || *source == DataType::String =>
            {
                self.error(
                    Code::Assignment,
                    loc,
                    format!("`{value}` is a value of type `{source}`, and the target is packed"),
                );
            }
            // The packed parts refuse a string (§6.16), and the string
            // parts refuse what a string does.
            (Typed::Mixed, Typed::Known(DataType::String)) => {
                self.compare_assigned(&Typed::Packed, source, loc, value);
            }
            (Typed::Mixed, Typed::Known(source)) => {
                self.compare_assignment_types(&DataType::String, source, loc, value);
            }
            (Typed::Known(target), Typed::Operator)
                if target.is_aggregate() && !self.reported_in_apart_from_selects(loc) =>
            {
                self.error(
                    Code::Assignment,
                    loc,
                    format!(
                        "`{value}` is the value of an operator, and the target has type `{target}`"
                    ),
                );
            }
            _ => {}
        }
    }

    /// Reports a value that is not assignment-compatible with its target.
    pub(super) fn compare_assignment_types(
        &mut self,
        target: &DataType,
        source: &DataType,
        loc: Loc,
        value: &str,
    ) {
        // Lowering has already refused a call that returns no value.
        if *source == DataType::Void && self.reported_in_apart_from_selects(loc) {
            return;
        }
        if target.incompatible_assignment_from(source) {
            self.error(
                Code::Assignment,
                loc,
                format!(
                    "`{value}` is a value of type `{source}`, and the target has type `{target}`"
                ),
            );
        }
    }
}

/// Whether a node only wraps the expression inside it.
fn is_grouping(node: &SyntaxNode) -> bool {
    matches!(node.kind(), EXPR | PAREN_EXPR)
}

/// The expression inside its parentheses.
fn ungrouped(node: &SyntaxNode) -> SyntaxNode {
    let mut node = node.clone();
    while is_grouping(&node) {
        let Some(inner) = node.child_after_attributes() else {
            break;
        };
        node = inner;
    }
    node
}

/// Whether the expression, inside its parentheses, is an operator applied to
/// operands.
fn is_operation(node: &SyntaxNode) -> bool {
    matches!(
        ungrouped(node).kind(),
        UNARY_EXPR | BINARY_EXPR | CONDITIONAL_EXPR
    )
}

/// Only a simple or escaped identifier can declare an implicit net (§6.10).
pub(super) fn implicit_name(node: &SyntaxNode) -> Option<&str> {
    match node.first_token()?.kind() {
        IDENT | ESCAPED_IDENT => simple_name(node),
        _ => None,
    }
}

/// The simple identifier a node is, when it is one: a name with no select.
pub(crate) fn simple_name(node: &SyntaxNode) -> Option<&str> {
    (node.kind() == PATH_EXPR
        && node.child_node(SELECT).is_none()
        && node.child_nodes(PATH_NAME).count() == 1)
        .then(|| node.child_text(PATH_NAME))
        .flatten()
}

/// Whether a system name, without its `$`, is one of the twelve system
/// timing checks (IEEE 1364-2005 clause 15; IEEE 1800 clause 31).
pub(super) fn is_timing_check(name: &str) -> bool {
    TimingCheckKind::from_name(&format!("${name}")).is_some()
}

/// Whether a system name, without its `$`, names a call that returns no
/// value: a system task (IEEE 1364-2005 clause 17; IEEE 1800 clauses 20
/// and 21), or a system timing check, which a specify block alone holds
/// (IEEE 1364-2005 clause 15; IEEE 1800 clause 31). Each is a statement.
/// A name the standard does not have may be a function of the user's.
pub(super) fn returns_no_value(name: &str) -> bool {
    is_system_task(name) || is_timing_check(name)
}

/// Whether the writability check applies to the argument at `position` of a
/// system task or function (see [`written_argument_positions`]). `$cast` and
/// `$value$plusargs` check their destinations on their own.
fn writes_argument(name: &str, position: usize) -> bool {
    !matches!(name, "cast" | "value$plusargs")
        && written_argument_positions(name).contains(&position)
}

/// Whether an explicit slot can be empty in a call without a fixed list
/// of optional operands. A user-defined system call interprets its own slots.
fn allows_omission(name: &str, position: usize) -> bool {
    match name {
        "error" | "warning" | "info" => true,
        "dumpports" => position == 0,
        "fatal" | "sformatf" => position >= 1,
        "sformat" => position >= 2,
        // Both references read the suffix left out, and Icarus Verilog
        // refuses each of the other three.
        "timeformat" => position == 2,
        // Assertion type, directive type and levels precede the list of
        // scopes or assertions (IEEE 1800 §20.12).
        "assertcontrol" => (1..=3).contains(&position),
        _ => match name.strip_suffix(['b', 'h', 'o']).unwrap_or(name) {
            "display" | "write" | "strobe" | "monitor" => true,
            "fdisplay" | "fwrite" | "fstrobe" | "fmonitor" | "swrite" => position >= 1,
            _ => !is_system_task(name) && !is_standard_function(name),
        },
    }
}

/// Whether the argument of a system task at `position` can name a scope of
/// the design, where the syntax of the task gives it a module (IEEE 1800
/// §20.4.1, §21.7.1.2, §21.7.3.1, §32.9): `$printtimescale` in its one
/// place, `$dumpvars` after its levels, `$dumpports` before its file, and
/// `$sdf_annotate` in the place of the module instance. The arguments of
/// every other system task are expressions (A.2.2.2), and a scope is no
/// value.
pub(super) fn takes_a_scope(name: &str, position: usize) -> bool {
    match name {
        "printtimescale" | "dumpports" => true,
        "dumpvars" => position > 0,
        "sdf_annotate" => position == 1,
        _ => false,
    }
}

/// A unary operator's keyword.
fn unary_op(text: &str) -> Option<UnaryOp> {
    Some(match text {
        "+" => UnaryOp::Plus,
        "-" => UnaryOp::Minus,
        "!" => UnaryOp::LogicalNot,
        "~" => UnaryOp::BitNot,
        "&" => UnaryOp::ReduceAnd,
        "~&" => UnaryOp::ReduceNand,
        "|" => UnaryOp::ReduceOr,
        "~|" => UnaryOp::ReduceNor,
        "^" => UnaryOp::ReduceXor,
        "~^" | "^~" => UnaryOp::ReduceXnor,
        _ => return None,
    })
}

/// A binary operator's token.
pub(super) fn binary_op(kind: SyntaxKind) -> Option<BinaryOp> {
    Some(match kind {
        PLUS => BinaryOp::Add,
        DASH => BinaryOp::Sub,
        STAR => BinaryOp::Mul,
        SLASH => BinaryOp::Div,
        PERCENT => BinaryOp::Rem,
        POW => BinaryOp::Pow,
        AND2 => BinaryOp::LogicalAnd,
        OR2 => BinaryOp::LogicalOr,
        LT => BinaryOp::Less,
        LE => BinaryOp::LessEq,
        GT => BinaryOp::Greater,
        GE => BinaryOp::GreaterEq,
        EQ2 => BinaryOp::Eq,
        NE => BinaryOp::Ne,
        EQ3 => BinaryOp::CaseEq,
        NE3 => BinaryOp::CaseNe,
        EQ_QUESTION => BinaryOp::WildcardEq,
        NE_QUESTION => BinaryOp::WildcardNe,
        AMP => BinaryOp::BitAnd,
        PIPE => BinaryOp::BitOr,
        CARET => BinaryOp::BitXor,
        TILDE_CARET | CARET_TILDE => BinaryOp::BitXnor,
        SHL => BinaryOp::ShiftLeft,
        SHR => BinaryOp::ShiftRight,
        ASHL => BinaryOp::ArithShiftLeft,
        ASHR => BinaryOp::ArithShiftRight,
        ARROW => BinaryOp::Implies,
        EQUIV => BinaryOp::Equiv,
        _ => return None,
    })
}

/// The section an unread expression belongs to, and how to name it.
fn unread_expression(kind: SyntaxKind, destination: bool) -> (Section, &'static str) {
    match kind {
        MACRO_ITEM => (Section::Macros, "a text macro left unexpanded"),
        INSIDE_EXPR => (Section::SvExpressions, "an `inside` expression"),
        MATCHES_EXPR => (Section::SvExpressions, "a `matches` expression"),
        ASSIGN_PATTERN | TYPED_ASSIGN_PATTERN if destination => (
            Section::SvExpressions,
            "an assignment pattern as the target of an assignment",
        ),
        ASSIGN_PATTERN | TYPED_ASSIGN_PATTERN => (Section::SvExpressions, "an assignment pattern"),
        STREAM_CONCAT => (Section::SvExpressions, "a streaming concatenation"),
        TYPE_EXPR => (Section::SvExpressions, "a `type` expression"),
        NEW_EXPR => (Section::SvExpressions, "a `new` expression"),
        TAGGED_EXPR => (Section::SvExpressions, "a tagged union expression"),
        POSTFIX_EXPR => (Section::SvExpressions, "an increment or a decrement"),
        DIST_EXPR => (Section::Constraints, "a `dist` expression"),
        CYCLE_DELAY | FIRST_MATCH_EXPR | SEQUENCE_EXPR | PROPERTY_EXPR | PROPERTY_IF
        | PROPERTY_CASE | COND_PREDICATE => (Section::Assertions, "a property or a sequence"),
        _ => (Section::SvExpressions, "an expression of IEEE 1800"),
    }
}
