//! Writes to an assignment pattern: `'{a, b} = c;` and `T'{a, b} = c;` in a
//! process and in a continuous assignment (IEEE 1800-2017 §10.9, Annex
//! A.6.7.1 and A.8.5).
//!
//! The write is held as one assignment. Its right-hand side is the whole
//! value, and its left-hand side is an [`ExprKind::PatternTarget`], which
//! says what element of that value each target takes. The rules of §10.9
//! are those the typing layer applies in a function body. What may be
//! written is read from the lowered targets: a net pattern names nets and a
//! variable pattern variables.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

use super::expr::{implicit_name, AssignmentKind};
use super::{plan, Ctx, Elaborator, ImplicitNets};
use crate::design::{
    Code, Diagnostic, Expr, ExprId, ExprKind, Loc, ObjKind, PatternElement, Section, Type,
};
use crate::typing::pattern_target::{Member, PatternTarget, PatternWrite, OPERATOR_ON_PATTERN};

/// A lowered write to an assignment pattern, as its rules are checked: at
/// once, or when the hierarchical names of either side are resolved.
#[derive(Clone, Debug)]
pub(super) struct PatternAssignment {
    pub ctx: Ctx,
    pub kind: AssignmentKind,
    /// The lowered target, an [`ExprKind::PatternTarget`].
    pub lhs: ExprId,
    pub rhs: ExprId,
    /// The pattern as it is written, with its type.
    pub target: SyntaxNode,
    pub value: SyntaxNode,
}

impl Elaborator<'_> {
    /// Lowers the targets of the pattern `node`, in the order they are
    /// written. What each takes is filled in by
    /// [`Self::check_pattern_assignment`], once the type of the value is
    /// known.
    pub(super) fn lower_pattern_target(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let loc = self.loc(node);
        let rejected = ctx.implicit_nets == ImplicitNets::Target
            && self.hierarchy.files[self.unit as usize].rejects_assignment_target(node);
        // The parser has said what is wrong with either.
        if node.contains_error_node() || rejected {
            return self.unread_expr(loc);
        }
        let Some(target) = PatternTarget::cast(node) else {
            return self.unread_expr(loc);
        };
        let mut elements = Vec::new();
        for value in target.values() {
            let target = match value.kind() {
                ASSIGN_PATTERN | TYPED_ASSIGN_PATTERN => self.lower_pattern_target(ctx, &value),
                PATH_EXPR => self.pattern_member(ctx, &value),
                // The typing layer says why it is no target. The names in
                // it declare their nets still (§6.10).
                _ => {
                    self.declare_assigned_nets(ctx, &value);
                    self.unread_expr(self.loc(&value))
                }
            };
            elements.push(PatternElement { index: 0, target });
        }
        let ty = self.builder.add_type(Type::ERROR);
        self.builder.add_expr(Expr {
            kind: ExprKind::PatternTarget {
                ty,
                elements: elements.into_boxed_slice(),
            },
            loc,
        })
    }

    /// A name, or a select of one, as a target of a pattern. What a name
    /// gives that is no object, as `$time` or an enum member, is no target
    /// (A.8.5).
    fn pattern_member(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let expr = self.assignment_target(ctx, node);
        let base = self.select_base(expr);
        let loc = self.loc(node);
        if !self.names_object(base)
            && !matches!(self.design().expr(base).kind, ExprKind::Unsupported)
            && !self.reported_in_apart_from_selects(loc)
        {
            let message = format!(
                "`{}` is not a variable, and each target of an assignment pattern is one",
                node.text()
            );
            self.error(Code::Assignment, loc, message);
        }
        expr
    }

    /// Declares the implicit nets of a continuous assignment's target that
    /// is not lowered name by name (IEEE 1800 §6.10, §10.9, §11.4.14.3).
    pub(super) fn declare_assigned_nets(&mut self, ctx: Ctx, node: &SyntaxNode) {
        if ctx.implicit_nets != ImplicitNets::Target {
            return;
        }
        let mut paths = Vec::new();
        crate::names::assigned_net_names(node, &mut paths);
        for path in paths {
            if let Some(name) = implicit_name(&path) {
                self.expression_object(ctx, name, self.loc(&path), true);
            }
        }
    }

    /// An assignment operator or an increment reads its left-hand side,
    /// and a pattern there has no value (IEEE 1800-2017 §10.9, §11.4.1).
    pub(super) fn refuse_operator_on_pattern(&mut self, pattern: &SyntaxNode) {
        let loc = self.loc(pattern);
        self.error(Code::Assignment, loc, OPERATOR_ON_PATTERN.to_owned());
    }

    /// Checks the rules of §10.9 and gives each target its element, or
    /// leaves both until the hierarchical names of either side are resolved.
    pub(super) fn check_pattern_assignment(&mut self, write: PatternAssignment) {
        // The parser has reported a target that was not lowered.
        if matches!(self.design().expr(write.lhs).kind, ExprKind::Unsupported) {
            return;
        }
        // So it has a value that is missing.
        if write.value.contains_error_node() || write.value.first_token().is_none() {
            self.builder.set_expr(write.lhs, ExprKind::Unsupported);
            return;
        }
        match self.retype_pattern(&write) {
            Some(retype) => self.check_pattern_later(write, retype),
            None => self.finish_pattern_assignment(&write, self.lowered()),
        }
    }

    /// [`Self::check_pattern_assignment`] with the types of the
    /// hierarchical names in `lowered`.
    pub(super) fn finish_pattern_assignment(
        &mut self,
        write: &PatternAssignment,
        lowered: plan::Lowered<'_>,
    ) {
        let PatternAssignment {
            ctx,
            kind,
            lhs,
            rhs,
            ..
        } = *write;
        let (at, value) = (self.loc(&write.target), self.loc(&write.value));
        let Some(target) = PatternTarget::cast(&write.target) else {
            return;
        };
        let (checked, found) = self.with_expression_site(ctx, value, |site| {
            plan::inspect_expression_resolved(
                self.hierarchy,
                ctx.plan_scope,
                site,
                lowered,
                |evaluator| evaluator.check_lowered_pattern_target(&target, &write.value),
            )
        });
        for diagnostic in &found {
            self.report_in_pattern_assignment(at, value, diagnostic);
        }
        let checked = checked.filter(|_| found.is_empty());
        self.check_pattern_objects(kind, lhs, checked.is_some());
        let Some(checked) = checked else {
            self.drop_pattern_target(lhs, at, value);
            return;
        };
        // The braces give the elements of an unpacked array (§10.10), which
        // the lowered concatenation of bits does not hold.
        if checked.explicit && checked.source.is_aggregate() && self.is_concatenation(rhs) {
            self.unsupported(
                Section::SvAssignments,
                value,
                "an unpacked array concatenation",
            );
            self.drop_pattern_target(lhs, at, value);
        } else if !self.place_elements(lhs, &checked) {
            self.drop_pattern_target(lhs, at, value);
        }
    }

    /// Reports what the typing layer found in either side of the write,
    /// unless lowering has reported the same place.
    fn report_in_pattern_assignment(&mut self, target: Loc, value: Loc, found: &Diagnostic) {
        // What a called function declares is reported where it stands, and a
        // construct the typing layer does not read is no error of the write.
        let Some(at) = found
            .loc
            .filter(|at| target.contains(*at) || value.contains(*at))
            .filter(|_| found.code != Code::Unsupported)
        else {
            return;
        };
        if self.reported_around(Some(at)) {
            return;
        }
        let mut found = found.clone();
        if found.code == Code::Parameter {
            found.code = Code::Assignment;
        }
        self.hierarchy_diagnostic(&found);
    }

    /// Holds nothing for a target that is in error. One that nothing was
    /// reported for is a gap of elaboration, and is never dropped silently.
    pub(super) fn drop_pattern_target(&mut self, lhs: ExprId, target: Loc, value: Loc) {
        if !self.reported_in_apart_from_selects(target)
            && !self.reported_in_apart_from_selects(value)
            && !self.reported_around(Some(target))
        {
            self.unsupported_pattern_target(target);
        }
        self.builder.set_expr(lhs, ExprKind::Unsupported);
    }

    fn unsupported_pattern_target(&mut self, at: Loc) {
        self.unsupported(
            Section::SvExpressions,
            at,
            "an assignment pattern as the target of an assignment",
        );
    }

    /// Gives each target the index of its element in the type the pattern
    /// takes apart: the first takes the one at the left bound (IEEE
    /// 1800-2017 §10.9, §7.6). `false` for a type that is no unpacked array
    /// the design holds, and for a target that was not read.
    fn place_elements(&mut self, pattern: ExprId, write: &PatternWrite) -> bool {
        let Some(ty) = plan::elaborated_type(&write.source) else {
            return false;
        };
        let Some(&dim) = ty.unpacked.first() else {
            return false;
        };
        let ExprKind::PatternTarget { elements, .. } = &self.design().expr(pattern).kind else {
            return false;
        };
        let mut elements = elements.clone();
        let step = if dim.left <= dim.right { 1 } else { -1 };
        let mut index = dim.left;
        for (element, member) in elements.iter_mut().zip(&write.members) {
            element.index = index;
            index = index.wrapping_add(step);
            let placed = match member {
                Member::Pattern(inner) => self.place_elements(element.target, inner),
                Member::Variable(_) => !matches!(
                    self.design().expr(element.target).kind,
                    ExprKind::Unsupported
                ),
            };
            if !placed {
                return false;
            }
        }
        let ty = self.builder.add_type(ty);
        self.builder
            .set_expr(pattern, ExprKind::PatternTarget { ty, elements });
        true
    }

    /// A pattern target of a process names variables, and one of a
    /// continuous assignment nets alone or variables alone: it is a
    /// `variable_lvalue` or a `net_lvalue`, and so is each of its targets
    /// (IEEE 1800-2017 Annex A.8.5, §10.3.2). Which of the two a pattern is
    /// that is not `valid` otherwise is not asked.
    fn check_pattern_objects(&mut self, kind: AssignmentKind, pattern: ExprId, valid: bool) {
        let mut leaves = Vec::new();
        let mut pending = vec![pattern];
        while let Some(expr) = pending.pop() {
            if let ExprKind::PatternTarget { elements, .. } = &self.design().expr(expr).kind {
                pending.extend(elements.iter().rev().map(|element| element.target));
                continue;
            }
            let ExprKind::Ref(id) = self.design().expr(self.select_base(expr)).kind else {
                continue;
            };
            let object = self.design().object(id);
            let net = match object.kind {
                ObjKind::Net(_) => true,
                ObjKind::Var => false,
                // No kind of target, which is reported as it is lowered.
                _ => continue,
            };
            let loc = self.design().expr(expr).loc;
            let written = self.design().sources().text(loc).unwrap_or(&object.name);
            leaves.push((loc, written.to_owned(), net));
        }
        let mixed = valid && leaves.iter().any(|(_, _, net)| *net);
        for (loc, name, net) in leaves {
            let message = match (kind, net) {
                (AssignmentKind::Procedural, true) => {
                    format!("cannot assign to net `{name}`, the target shall be a variable")
                }
                (AssignmentKind::Net, false) if mixed => format!(
                    "`{name}` is a variable, and the assignment pattern assigns nets: its targets \
                     are all nets or all variables (IEEE 1800 §10.9, A.8.5)"
                ),
                _ => continue,
            };
            if !self.reported_around(Some(loc)) {
                self.error(Code::Assignment, loc, message);
            }
        }
    }
}

/// The left-hand side of `node`, where it is an assignment pattern.
pub(super) fn pattern_written(node: &SyntaxNode) -> Option<SyntaxNode> {
    let target = ast::Lvalue::from_syntax(node.child_node(LVALUE)?).expr()?;
    PatternTarget::cast(&target).is_some().then_some(target)
}
