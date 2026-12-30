//! Leaf patterns in a pattern-matching case (IEEE 1800-2017 §12.6, §12.6.1).

use super::{fail, readable_as_truth, report, validate::BodyError, Frame, FrameMode, Local, Ran};
use crate::typing::{
    case::{CaseComparison, DontCares},
    evaluator::SELF,
    Binding, DataType, Diagnostics, Evaluator, Value,
};
use iapyx_syntax::{
    ast::{self, AstNode},
    SyntaxKind, SyntaxNode,
};
use std::rc::Rc;

/// A constant starts as an expression. The declaration walk resolves it once
/// in the context of the comparison, even when control never reaches its
/// arm.
#[derive(Clone)]
pub(super) enum Pattern<C> {
    Constant(C),
    Variable(SyntaxNode),
    Wildcard,
}

impl Pattern<SyntaxNode> {
    pub(super) fn of(item: &ast::CaseItem) -> Result<Self, BodyError> {
        let pattern = item.syntax().children().next().ok_or_else(|| {
            BodyError::Invalid(
                item.syntax().text_range(),
                "the case item has no pattern".into(),
            )
        })?;
        let unsupported = match pattern.kind() {
            SyntaxKind::PATTERN => {
                return Ok(match pattern.child_node(SyntaxKind::PATH_EXPR) {
                    Some(name) => Self::Variable(name),
                    None => Self::Wildcard,
                });
            }
            SyntaxKind::ASSIGN_PATTERN => "a structure pattern",
            SyntaxKind::TAGGED_EXPR => "a tagged union pattern",
            _ => return Ok(Self::Constant(pattern)),
        };
        let mut diagnostics = Diagnostics::new();
        diagnostics.unsupported(
            pattern.text_range(),
            format!("{unsupported} in a pattern-matching case"),
        );
        Err(BodyError::Reported(Box::new(diagnostics)))
    }
}

impl Frame<'_> {
    fn bind_pattern_variable(&mut self, name: &SyntaxNode, ty: &DataType, value: Option<Value>) {
        self.bind(
            name.text(),
            Local::Variable(
                Binding::Value {
                    ty: ty.clone(),
                    value,
                },
                None,
            ),
        );
    }

    /// Resolves the patterns of a pattern-matching case. The constant ones
    /// compare with the selector as the items of a `case` do (§12.5): the
    /// selector and all of them are read at the width of the longest, and as
    /// unsigned when one is unsigned.
    pub(super) fn check_case_patterns(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        case: &ast::CaseStmt,
        ty: &DataType,
    ) -> Result<(), ()> {
        let mut patterns = Vec::new();
        let mut constants = Vec::new();
        let mut types = vec![ty.clone()];
        for item in case.arms().filter_map(ast::CaseItem::cast) {
            let pattern = Pattern::of(&item).map_err(|error| error.report(evaluator.diags))?;
            if let Pattern::Constant(expr) = &pattern {
                if ty.bit_width().is_none() {
                    return report(
                        evaluator,
                        expr.text_range(),
                        format!(
                            "a constant case pattern requires an integral selector, found {ty}"
                        ),
                    );
                }
                let errors = evaluator.diags.error_count();
                let found = self.read(evaluator, |inner| {
                    let mut constant = inner.in_constant_scope();
                    let found = constant.value_of_node(expr, SELF, false).ty;
                    // Typing does not read a skipped operand's value, but it
                    // shall be constant all the same (§11.2.1, §11.4.7).
                    if found != DataType::Error {
                        constant.check_constant_expression(expr);
                    }
                    found
                });
                if evaluator.diags.error_count() != errors {
                    return Err(());
                }
                if !found.is_integral() {
                    return report(
                        evaluator,
                        expr.text_range(),
                        format!("a constant case pattern must be integral, found {found}"),
                    );
                }
                types.push(found);
                constants.push(expr.clone());
            }
            patterns.push((item.syntax().text_range(), pattern));
        }
        let comparison = if constants.is_empty() {
            None
        } else {
            let Ok(comparison) = CaseComparison::of(&types) else {
                return report(
                    evaluator,
                    case.syntax().text_range(),
                    "the patterns of this case cannot be compared with its selector",
                );
            };
            Some(comparison)
        };
        let mut resolved = Vec::new();
        for (range, pattern) in patterns {
            let pattern = match pattern {
                Pattern::Wildcard => Pattern::Wildcard,
                Pattern::Variable(name) => Pattern::Variable(name),
                Pattern::Constant(expr) => {
                    let context = comparison.map_or(SELF, CaseComparison::context);
                    let errors = evaluator.diags.error_count();
                    let result = self.read(evaluator, |inner| {
                        inner
                            .in_constant_scope()
                            .value_of_node(&expr, context, true)
                    });
                    if evaluator.diags.error_count() != errors {
                        return Err(());
                    }
                    let Some(value) = result.value else {
                        return report(
                            evaluator,
                            expr.text_range(),
                            "a case pattern must be a constant expression",
                        );
                    };
                    Pattern::Constant(value)
                }
            };
            resolved.push((range, pattern));
        }
        if mode == FrameMode::CheckDeclarations {
            let declarations = Rc::make_mut(&mut self.declarations);
            declarations.case_patterns.extend(resolved);
            if let Some(comparison) = comparison {
                declarations
                    .case_comparisons
                    .insert(case.syntax().text_range(), comparison);
            }
        }
        Ok(())
    }

    /// Checks one arm in its own scope: its variable and its guard.
    pub(super) fn check_match_arm(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        item: &ast::CaseItem,
        ty: &DataType,
    ) -> Result<(), ()> {
        if let Pattern::Variable(name) =
            Pattern::of(item).map_err(|error| error.report(evaluator.diags))?
        {
            self.bind_pattern_variable(&name, ty, None);
        }
        if let Some(guard) = item.guard() {
            let ty = self.read_for_check(evaluator, mode, |inner| {
                inner.value_of_node(&guard, SELF, false).ty
            });
            if ty == DataType::Error {
                return Err(());
            }
            if !readable_as_truth(&ty) {
                return report(evaluator, guard.text_range(), format!("a case pattern guard shall be integral, real or a string, and this is a {ty}"));
            }
        }
        Ok(())
    }

    pub(super) fn case_matches(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        case: &ast::CaseStmt,
        selector: &SyntaxNode,
    ) -> Ran {
        let declarations = Rc::clone(&self.declarations);
        let comparison = declarations
            .case_comparisons
            .get(&case.syntax().text_range())
            .copied();
        // The selector is read once. Where a constant pattern is longer, it
        // is read at that width for the comparison, and a pattern variable
        // takes the bits of it that the selector's own type holds.
        let selected = self.read(evaluator, |inner| match comparison {
            Some(comparison) => {
                let ty = inner.value_of_node(selector, SELF, false).ty;
                let mut selected = inner.eval(selector, comparison.context(), true);
                selected.ty = ty;
                selected
            }
            None => inner.evaluate_whole(selector),
        });
        let value = selected.value.ok_or(())?;
        let binding = match (&value, comparison) {
            (Value::Int(bits, _), Some(_)) => {
                let width = selected.ty.bit_width().ok_or(())?;
                let sign = selected.ty.sign().unwrap_or_default();
                Value::Int(bits.resized(width, sign), sign)
            }
            _ => value.clone(),
        };
        let dont_cares = DontCares::of_keyword(case.keyword().unwrap_or_default());
        let mut default = None;
        for arm in case.arms() {
            let Some(item) = ast::CaseItem::cast(arm.clone()) else {
                default = ast::CaseDefault::cast(arm).and_then(|arm| arm.statement());
                continue;
            };
            let Some(pattern) = declarations.case_patterns.get(&item.syntax().text_range()) else {
                return fail(
                    evaluator,
                    item.syntax().text_range(),
                    "internal error: the case pattern was not resolved",
                );
            };
            if let Pattern::Constant(constant) = pattern {
                let matched = comparison
                    .and_then(|comparison| comparison.matches(&value, constant, dont_cares));
                let Some(matched) = matched else {
                    return fail(
                        evaluator,
                        item.syntax().text_range(),
                        "internal error: the case pattern cannot be compared",
                    );
                };
                if !matched {
                    continue;
                }
            }
            let ran = self.scoped(|frame| {
                if let Pattern::Variable(name) = pattern {
                    frame.bind_pattern_variable(name, &selected.ty, Some(binding.clone()));
                }
                if let Some(guard) = item.guard() {
                    if frame.truth_of(evaluator, &guard)? != Some(true) {
                        return Ok(None);
                    }
                }
                frame.body(evaluator, item.statement()).map(Some)
            })?;
            if let Some(flow) = ran {
                return Ok(flow);
            }
        }
        match default {
            Some(body) => self.execute(evaluator, &body),
            None => Ok(super::Flow::Next),
        }
    }
}
