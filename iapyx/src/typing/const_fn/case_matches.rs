//! Leaf patterns in a pattern-matching case (IEEE 1800-2017 §12.6, §12.6.1).

use super::{readable_as_truth, report, validate::BodyError, Frame, FrameMode, Local, Ran};
use crate::typing::{
    case::DontCares,
    evaluator::{Context, SELF},
    Binding, DataType, Diagnostics, Evaluator, Value,
};
use iapyx_syntax::{
    ast::{self, AstNode},
    SyntaxKind, SyntaxNode,
};
use iapyx_value::Sign;
use std::rc::Rc;

/// A constant starts as an expression. The declaration walk resolves it once
/// in the selector's width, even when control never reaches this arm.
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

    pub(super) fn check_match_arm(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        item: &ast::CaseItem,
        ty: &DataType,
    ) -> Result<(), ()> {
        let pattern = Pattern::of(item).map_err(|error| error.report(evaluator.diags))?;
        let checked = match pattern {
            Pattern::Wildcard => Pattern::Wildcard,
            Pattern::Variable(name) => {
                self.bind_pattern_variable(&name, ty, None);
                Pattern::Variable(name)
            }
            Pattern::Constant(expr) => {
                let Some(width) = ty.bit_width() else {
                    return report(
                        evaluator,
                        expr.text_range(),
                        format!(
                            "a constant case pattern requires an integral selector, found {ty}"
                        ),
                    );
                };
                let errors = evaluator.diags.error_count();
                let result = self.read(evaluator, |inner| {
                    inner
                        .in_constant_scope()
                        .value_of_node(&expr, Context::of_target(ty), true)
                });
                if evaluator.diags.error_count() != errors {
                    return Err(());
                }
                if !result.ty.is_integral() {
                    return report(
                        evaluator,
                        expr.text_range(),
                        format!(
                            "a constant case pattern must be integral, found {}",
                            result.ty
                        ),
                    );
                }
                let Some(Value::Int(bits, sign)) = result.value else {
                    return report(
                        evaluator,
                        expr.text_range(),
                        "a case pattern must be a constant expression",
                    );
                };
                // Keep x and z for casez and casex, including for a two-state selector.
                Pattern::Constant(bits.resized(width, sign))
            }
        };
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
        if mode == FrameMode::CheckDeclarations {
            Rc::make_mut(&mut self.declarations)
                .case_patterns
                .insert(item.syntax().text_range(), checked);
        }
        Ok(())
    }

    pub(super) fn case_matches(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        case: &ast::CaseStmt,
        selector: &SyntaxNode,
    ) -> Ran {
        let selected = self.read(evaluator, |inner| inner.evaluate_whole(selector));
        let value = selected.value.ok_or(())?;
        let dont_cares = DontCares::of_keyword(case.keyword().unwrap_or_default());
        let declarations = Rc::clone(&self.declarations);
        let mut default = None;
        for arm in case.arms() {
            let Some(item) = ast::CaseItem::cast(arm.clone()) else {
                default = ast::CaseDefault::cast(arm).and_then(|arm| arm.statement());
                continue;
            };
            let pattern = declarations
                .case_patterns
                .get(&item.syntax().text_range())
                .ok_or(())?;
            if let Pattern::Constant(bits) = pattern {
                if !dont_cares.equal(value.bits().ok_or(())?, bits, Sign::Unsigned) {
                    continue;
                }
            }
            let ran = self.scoped(|frame| {
                if let Pattern::Variable(name) = pattern {
                    frame.bind_pattern_variable(name, &selected.ty, Some(value.clone()));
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
