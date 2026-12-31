//! The patterns of a pattern-matching case and of the condition of a
//! conditional statement (IEEE 1800-2017 §12.6, §12.6.1, §12.6.2): constants,
//! wildcards, variables, and structures and tagged unions of them.

use crate::typing::constructs::{flag, member_key};

use super::{fail, readable_as_truth, report, validate::BodyError, Frame, FrameMode, Local, Ran};
use crate::typing::{
    case::{CaseComparison, DontCares},
    data_type::{Member, StructType},
    evaluator::Evaluated,
    evaluator::SELF,
    expr::{Selection, Tag},
    scope::{identifier_key, ConstantName},
    Binding, DataType, Evaluator, Resolver, Value,
};
use iapyx_syntax::{
    ast::{self, AstNode},
    SyntaxElement, SyntaxKind, SyntaxNode, TextRange,
};
use iapyx_value::Bit;
use std::rc::Rc;

/// A pattern over the constants `C` whose structures name their members by
/// `M`. It is read as written, then against the selector's type, and then
/// with its constants evaluated, even when control never reaches its arm.
#[derive(Clone)]
pub(super) enum Pattern<C, M> {
    Constant(C),
    Variable(SyntaxNode),
    Wildcard,
    /// A structure pattern and the range it is written at.
    Structure(TextRange, Vec<(M, Pattern<C, M>)>),
    /// `tagged Member pattern`, or `tagged Member` alone, and the range it is
    /// written at.
    Tagged(TextRange, M, Option<Box<Pattern<C, M>>>),
}

/// The member a written pattern names, or `None` for one given by position.
pub(super) type Written = Pattern<SyntaxNode, Option<SyntaxNode>>;

/// A member of the struct a structure pattern matches, and its index.
#[derive(Clone)]
pub(super) struct Field {
    index: usize,
    member: Member,
    /// The tag a tagged union holds for the member.
    tag: Option<Rc<Tag>>,
}

#[derive(Clone)]
pub(super) struct PredicatePattern {
    pattern: Resolved,
    ty: DataType,
    comparison: Option<CaseComparison>,
}

/// A term of a predicate of several terms or of a `matches` (§12.6.2).
#[derive(Clone)]
pub(super) enum Term {
    /// `operand matches pattern`, and the node it is written at.
    Match {
        node: SyntaxNode,
        operand: SyntaxNode,
        pattern: SyntaxNode,
    },
    /// An expression read as a condition.
    Truth(SyntaxNode),
}

/// The terms of the condition of a conditional statement, in the order they
/// are read, or `None` for a condition that is one expression and no
/// `matches`.
pub(super) fn predicate_terms(condition: &SyntaxNode) -> Option<Vec<Term>> {
    let mut terms = Vec::new();
    flatten(condition, &mut terms);
    (terms.len() > 1 || terms.iter().any(|term| matches!(term, Term::Match { .. })))
        .then_some(terms)
}

/// A `matches` that leads a predicate holds the terms after it as its guards;
/// any other leading term stands in a `COND_PREDICATE` with them.
fn flatten(node: &SyntaxNode, terms: &mut Vec<Term>) {
    match node.kind() {
        SyntaxKind::MATCHES_EXPR => {
            let mut children = node.children();
            if let (Some(operand), Some(pattern)) = (children.next(), children.next()) {
                terms.push(Term::Match {
                    node: node.clone(),
                    operand: operand.clone(),
                    pattern: pattern.clone(),
                });
            }
            for guard in node.child_nodes(SyntaxKind::PATTERN_GUARD) {
                if let Some(term) = guard.children().next() {
                    flatten(&term, terms);
                }
            }
        }
        SyntaxKind::COND_PREDICATE | SyntaxKind::PATTERN_GUARD => {
            for child in node.children() {
                flatten(&child, terms);
            }
        }
        _ => match node.children().next() {
            Some(child)
                if node.kind() == SyntaxKind::EXPR
                    && matches!(
                        child.kind(),
                        SyntaxKind::MATCHES_EXPR | SyntaxKind::COND_PREDICATE
                    ) =>
            {
                flatten(&child, terms)
            }
            _ => terms.push(Term::Truth(node.clone())),
        },
    }
}

/// The value a pattern is matched against, read once.
struct Matched {
    value: Value,
    /// The bits the type of the value holds, where a longer constant pattern
    /// had it read wider.
    binding: Value,
    ty: DataType,
}

/// A constant of a pattern and how it compares with the value it matches.
pub(super) type Resolved = Pattern<(Value, CaseComparison), Field>;

fn invalid<T>(node: &SyntaxNode, message: impl Into<String>) -> Result<T, BodyError> {
    Err(BodyError::Invalid(node.text_range(), message.into()))
}

impl Written {
    /// Reads the pattern written at `pattern`.
    pub(super) fn at(pattern: &SyntaxNode) -> Result<Self, BodyError> {
        Self::read(pattern, &mut Vec::new())
    }

    pub(super) fn of(item: &ast::CaseItem) -> Result<Self, BodyError> {
        let Some(pattern) = item.syntax().children().next() else {
            return invalid(item.syntax(), "the case item has no pattern");
        };
        Self::at(&pattern)
    }

    /// Reads one pattern. `names` holds the identifiers the whole pattern of
    /// the arm has bound so far, which shall be unique (§12.6).
    fn read(pattern: &SyntaxNode, names: &mut Vec<String>) -> Result<Self, BodyError> {
        match pattern.kind() {
            SyntaxKind::PATTERN => match pattern.child_node(SyntaxKind::PATH_EXPR) {
                Some(name) => Self::variable(name.clone(), names),
                None => Ok(Self::Wildcard),
            },
            SyntaxKind::ASSIGN_PATTERN => Self::structure(pattern.clone(), names),
            SyntaxKind::TAGGED_EXPR => Self::tagged(pattern.clone(), names),
            SyntaxKind::REPLICATION => invalid(pattern, "a replication is not a pattern"),
            _ => Ok(Self::Constant(pattern.clone())),
        }
    }

    fn tagged(pattern: SyntaxNode, names: &mut Vec<String>) -> Result<Self, BodyError> {
        let mut children = pattern.children();
        let Some(member) = children.next() else {
            return invalid(&pattern, "`tagged` names no member");
        };
        let held = match children.next() {
            Some(held) => Some(Box::new(Self::read(&held, names)?)),
            None => None,
        };
        Ok(Self::Tagged(pattern.text_range(), Some(member), held))
    }

    fn variable(name: SyntaxNode, names: &mut Vec<String>) -> Result<Self, BodyError> {
        let text = name.text();
        let key = identifier_key(text).to_owned();
        if names.contains(&key) {
            return invalid(&name, format!("the pattern binds `{key}` twice"));
        }
        names.push(key);
        Ok(Self::Variable(name))
    }

    fn structure(pattern: SyntaxNode, names: &mut Vec<String>) -> Result<Self, BodyError> {
        let range = pattern.text_range();
        let mut fields: Vec<(Option<SyntaxNode>, Self)> = Vec::new();
        for item in pattern
            .child_nodes(SyntaxKind::PATTERN_ITEM)
            .filter_map(ast::PatternItem::cast)
        {
            if item.is_default() {
                return invalid(item.syntax(), "`default` is not a member pattern");
            }
            let mut children = item.syntax().children();
            let Some(first) = children.next() else {
                return invalid(item.syntax(), "a member of the pattern is missing");
            };
            let dotted = item
                .syntax()
                .children_with_tokens()
                .any(|element| element.kind() == SyntaxKind::DOT);
            let colon = item
                .syntax()
                .children_with_tokens()
                .any(|element| element.kind() == SyntaxKind::COLON);
            let field = match (dotted, colon) {
                (true, true) => {
                    return invalid(
                        item.syntax(),
                        "a named member pattern is written `member: pattern`",
                    )
                }
                (true, false) => (None, Self::variable(first, names)?),
                (false, false) => (None, Self::read(&first, names)?),
                (false, true) => {
                    let Some(value) = children.next() else {
                        return invalid(item.syntax(), "the member has no pattern");
                    };
                    (Some(first), Self::read(&value, names)?)
                }
            };
            if fields
                .first()
                .is_some_and(|(key, _)| key.is_some() != field.0.is_some())
            {
                return invalid(
                    item.syntax(),
                    "a structure pattern names every member or none",
                );
            }
            fields.push(field);
        }
        Ok(Self::Structure(range, fields))
    }

    /// Finds the member each part of a structure pattern matches in a value
    /// of type `ty`.
    fn against(&self, ty: &DataType) -> Result<Pattern<SyntaxNode, Field>, BodyError> {
        let (range, fields) = match self {
            Self::Constant(expr) => return Ok(Pattern::Constant(expr.clone())),
            Self::Variable(name) => return Ok(Pattern::Variable(name.clone())),
            Self::Wildcard => return Ok(Pattern::Wildcard),
            Self::Structure(range, fields) => (*range, fields),
            Self::Tagged(range, name, held) => {
                return Self::tagged_against(*range, name.as_ref(), held.as_deref(), ty)
            }
        };
        let fail = |message| Err(BodyError::Invalid(range, message));
        let record: &StructType = match ty {
            DataType::Struct(record) if !record.union => record,
            _ => {
                return fail(format!(
                    "a structure pattern matches a struct, and this is a {ty}"
                ))
            }
        };
        let positional = fields.first().is_none_or(|(key, _)| key.is_none());
        if positional && fields.len() != record.members.len() {
            return fail(format!(
                "a structure pattern by position needs one pattern for each of the {} members \
                 of {ty}, and this has {}",
                record.members.len(),
                fields.len()
            ));
        }
        let mut found: Vec<(Field, Pattern<SyntaxNode, Field>)> = Vec::new();
        for (position, (key, pattern)) in fields.iter().enumerate() {
            let index = match key {
                None => position,
                Some(key) => {
                    let Some(index) = member_key(key).and_then(|name| record.member_index(name))
                    else {
                        return invalid(key, format!("`{ty}` has no member `{}`", key.text()));
                    };
                    if found.iter().any(|(field, _)| field.index == index) {
                        return invalid(key, format!("member `{}` is given twice", key.text()));
                    }
                    index
                }
            };
            let member = record.members[index].clone();
            let pattern = pattern.against(&member.ty)?;
            let field = Field {
                index,
                member,
                tag: None,
            };
            found.push((field, pattern));
        }
        Ok(Pattern::Structure(range, found))
    }

    fn tagged_against(
        range: TextRange,
        name: Option<&SyntaxNode>,
        held: Option<&Self>,
        ty: &DataType,
    ) -> Result<Pattern<SyntaxNode, Field>, BodyError> {
        let record = match ty {
            DataType::Struct(record) if record.tagged => record,
            _ => {
                return Err(BodyError::Invalid(
                    range,
                    format!("a `tagged` pattern matches a tagged union, and this is a {ty}"),
                ))
            }
        };
        let Some(name) = name else {
            return Err(BodyError::Invalid(range, "`tagged` names no member".into()));
        };
        let Some(index) = member_key(name).and_then(|name| record.member_index(name)) else {
            return invalid(name, format!("`{ty}` has no member `{}`", name.text()));
        };
        let member = record.members[index].clone();
        let held = match held {
            Some(_) if member.ty == DataType::Void => {
                return invalid(
                    name,
                    format!(
                        "`{}` is a `void` member, which has no value to match",
                        name.text()
                    ),
                )
            }
            Some(held) => Some(Box::new(held.against(&member.ty)?)),
            None => None,
        };
        let field = Field {
            index,
            member,
            tag: Some(Rc::new(Tag::of(record, index))),
        };
        Ok(Pattern::Tagged(range, field, held))
    }
}

impl<C> Pattern<C, Field> {
    /// The variables the pattern binds in a value of type `ty`, each with the
    /// type its place in the pattern gives it.
    fn variables(&self, ty: &DataType, found: &mut Vec<(SyntaxNode, DataType)>) {
        match self {
            Self::Variable(name) => found.push((name.clone(), ty.clone())),
            Self::Structure(_, fields) => {
                for (field, pattern) in fields {
                    pattern.variables(&field.member.ty, found);
                }
            }
            Self::Tagged(_, field, held) => {
                if let Some(held) = held {
                    held.variables(&field.member.ty, found);
                }
            }
            Self::Constant(_) | Self::Wildcard => {}
        }
    }
}

impl Resolved {
    /// Whether `value`, of type `ty`, matches, adding what the variables of
    /// the pattern are bound to. `None` for a value the pattern was not
    /// resolved against.
    fn matches(
        &self,
        value: &Value,
        ty: &DataType,
        dont_cares: DontCares,
        bound: &mut Vec<(SyntaxNode, DataType, Value)>,
    ) -> Option<bool> {
        match self {
            Self::Constant((constant, comparison)) => {
                return comparison.matches(value, constant, dont_cares);
            }
            Self::Variable(name) => bound.push((name.clone(), ty.clone(), value.clone())),
            Self::Wildcard => {}
            Self::Structure(_, fields) => {
                for (field, pattern) in fields {
                    let member = &field.member;
                    let part = match value {
                        Value::Struct(members) => members.get(field.index)?.clone(),
                        Value::Int(bits, _) => {
                            Selection::member(member.offset, &member.ty).read(bits)
                        }
                        _ => return None,
                    };
                    if !pattern.matches(&part, &member.ty, dont_cares, bound)? {
                        return Some(false);
                    }
                }
            }
            Self::Tagged(_, field, held) => {
                let Value::Int(bits, _) = value else {
                    return None;
                };
                // A union with no known tag holds no member.
                if field.tag.as_ref()?.check(bits).is_err() {
                    return Some(false);
                }
                if let Some(held) = held {
                    let member = &field.member;
                    let part = Selection::member(member.offset, &member.ty).read(bits);
                    return held.matches(&part, &member.ty, dont_cares, bound);
                }
            }
        }
        Some(true)
    }
}

/// Where the constants of a pattern are read: in the frame of a constant
/// function, or in the scope of the expression the pattern stands in.
trait PatternReader {
    fn read_in<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T;
}

impl PatternReader for Frame<'_> {
    fn read_in<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        self.read(evaluator, body)
    }
}

/// The evaluator's own scope, for a predicate of `?:`.
struct InScope;

impl PatternReader for InScope {
    fn read_in<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        body(evaluator)
    }
}

/// The type of a constant in a pattern, which shall be an integral
/// constant expression (§12.6).
fn pattern_constant_type<R: PatternReader>(
    reader: &R,
    evaluator: &mut Evaluator<'_>,
    expr: &SyntaxNode,
) -> Result<DataType, ()> {
    let errors = evaluator.diags.error_count();
    let found = reader.read_in(evaluator, |inner| {
        let mut constant = inner.in_constant_scope();
        let found = constant.value_of_node(expr, SELF, false).ty;
        // Typing does not read a skipped operand's value, but it shall be
        // constant all the same (§11.2.1, §11.4.7).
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
    Ok(found)
}

/// Evaluates the constants of a pattern. A constant that is the whole
/// pattern of its arm compares as `whole` says; one inside a structure
/// pattern compares with its member alone.
fn resolve_pattern<R: PatternReader>(
    reader: &R,
    evaluator: &mut Evaluator<'_>,
    pattern: Pattern<SyntaxNode, Field>,
    ty: &DataType,
    whole: Option<CaseComparison>,
) -> Result<Resolved, ()> {
    Ok(match pattern {
        Pattern::Wildcard => Pattern::Wildcard,
        Pattern::Variable(name) => Pattern::Variable(name),
        Pattern::Structure(range, fields) => {
            let mut resolved = Vec::new();
            for (field, pattern) in fields {
                let member = field.member.ty.clone();
                let pattern = resolve_pattern(reader, evaluator, pattern, &member, None)?;
                resolved.push((field, pattern));
            }
            Pattern::Structure(range, resolved)
        }
        Pattern::Tagged(range, field, held) => {
            let held = match held {
                Some(held) => {
                    let member = field.member.ty.clone();
                    let held = resolve_pattern(reader, evaluator, *held, &member, None)?;
                    Some(Box::new(held))
                }
                None => None,
            };
            Pattern::Tagged(range, field, held)
        }
        Pattern::Constant(expr) => {
            let comparison = match whole {
                Some(comparison) => comparison,
                None => {
                    if !ty.is_integral() {
                        return report(
                            evaluator,
                            expr.text_range(),
                            format!("a constant pattern requires an integral member, found {ty}"),
                        );
                    }
                    let found = pattern_constant_type(reader, evaluator, &expr)?;
                    let Ok(comparison) = CaseComparison::of(&[ty.clone(), found]) else {
                        return report(
                            evaluator,
                            expr.text_range(),
                            "this constant cannot be compared with its member",
                        );
                    };
                    comparison
                }
            };
            let errors = evaluator.diags.error_count();
            let result = reader.read_in(evaluator, |inner| {
                inner
                    .in_constant_scope()
                    .value_of_node(&expr, comparison.context(), true)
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
            Pattern::Constant((value, comparison))
        }
    })
}

/// Reads the expression patterns are matched against. Where a constant
/// pattern is longer, it is read at that width for the comparison, and a
/// pattern variable takes the bits of it that its own type holds.
fn read_matched<R: PatternReader>(
    reader: &R,
    evaluator: &mut Evaluator<'_>,
    expr: &SyntaxNode,
    comparison: Option<CaseComparison>,
) -> Result<Matched, ()> {
    let selected = reader.read_in(evaluator, |inner| match comparison {
        Some(comparison) => {
            let ty = inner.value_of_node(expr, SELF, false).ty;
            let mut selected = inner.eval(expr, comparison.context(), true);
            selected.ty = ty;
            selected
        }
        None => inner.evaluate_whole(expr),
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
    Ok(Matched {
        value,
        binding,
        ty: selected.ty,
    })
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
    /// that are whole patterns compare with the selector as the items of a
    /// `case` do (§12.5): the selector and all of them are read at the width
    /// of the longest, and as unsigned when one is unsigned.
    pub(super) fn check_case_patterns(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        case: &ast::CaseStmt,
        ty: &DataType,
    ) -> Result<(), ()> {
        let mut patterns = Vec::new();
        let mut types = vec![ty.clone()];
        for item in case.arms().filter_map(ast::CaseItem::cast) {
            let pattern = Written::of(&item)
                .and_then(|pattern| pattern.against(ty))
                .map_err(|error| error.report(evaluator.diags))?;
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
                types.push(pattern_constant_type(self, evaluator, expr)?);
            }
            patterns.push((item.syntax().text_range(), pattern));
        }
        let comparison = if types.len() == 1 {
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
            let whole = matches!(pattern, Pattern::Constant(_))
                .then_some(comparison)
                .flatten();
            resolved.push((range, resolve_pattern(self, evaluator, pattern, ty, whole)?));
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

    /// Checks one term of the condition of a conditional statement: what a
    /// `matches` reads, its pattern against that type and the variables the
    /// pattern binds, which the terms after it and the first branch read.
    pub(super) fn check_predicate_term(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        term: &Term,
    ) -> Result<(), ()> {
        let (node, operand, pattern) = match term {
            Term::Match {
                node,
                operand,
                pattern,
            } => (node, operand, pattern),
            Term::Truth(expr) => return self.check_truth(evaluator, mode, expr, "a condition"),
        };
        let ty = self.read_for_check(evaluator, mode, |inner| {
            inner.value_of_node(operand, SELF, false).ty
        });
        if ty == DataType::Error {
            return Err(());
        }
        if ty == DataType::Void {
            return report(
                evaluator,
                operand.text_range(),
                "a `matches` needs an expression with a value",
            );
        }
        let pattern = Written::at(pattern)
            .and_then(|pattern| pattern.against(&ty))
            .map_err(|error| error.report(evaluator.diags))?;
        let comparison = match &pattern {
            Pattern::Constant(expr) => {
                if ty.bit_width().is_none() {
                    return report(
                        evaluator,
                        expr.text_range(),
                        format!("a constant pattern requires an integral expression, found {ty}"),
                    );
                }
                let found = pattern_constant_type(self, evaluator, expr)?;
                let Ok(comparison) = CaseComparison::of(&[ty.clone(), found]) else {
                    return report(
                        evaluator,
                        expr.text_range(),
                        "this pattern cannot be compared with its expression",
                    );
                };
                Some(comparison)
            }
            _ => None,
        };
        let mut variables = Vec::new();
        pattern.variables(&ty, &mut variables);
        let resolved = resolve_pattern(self, evaluator, pattern, &ty, comparison)?;
        if mode == FrameMode::CheckDeclarations {
            Rc::make_mut(&mut self.declarations)
                .predicate_patterns
                .insert(
                    node.text_range(),
                    PredicatePattern {
                        pattern: resolved,
                        ty,
                        comparison,
                    },
                );
        }
        for (name, ty) in variables {
            self.bind_pattern_variable(&name, &ty, None);
        }
        Ok(())
    }

    fn check_truth(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        expr: &SyntaxNode,
        what: &str,
    ) -> Result<(), ()> {
        let ty = self.read_for_check(evaluator, mode, |inner| {
            inner.value_of_node(expr, SELF, false).ty
        });
        if ty == DataType::Error {
            return Err(());
        }
        if !readable_as_truth(&ty) {
            return report(
                evaluator,
                expr.text_range(),
                format!("{what} shall be integral, real or a string, and this is a {ty}"),
            );
        }
        Ok(())
    }

    /// Reads the terms of a condition in order, up to the first that does not
    /// hold, binding the variables of each pattern that matches (§12.6.2).
    /// The caller opens the scope the variables live in.
    pub(super) fn predicate_holds(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        terms: &[Term],
    ) -> Result<bool, ()> {
        let declarations = Rc::clone(&self.declarations);
        let mut holds = true;
        for term in terms {
            let (node, operand) = match term {
                Term::Match { node, operand, .. } => (node, operand),
                Term::Truth(expr) => {
                    if holds {
                        holds = self.truth_of(evaluator, expr)? == Some(true);
                    } else {
                        self.check_skipped_calls(evaluator, expr)?;
                    }
                    continue;
                }
            };
            let Some(resolved) = declarations.predicate_patterns.get(&node.text_range()) else {
                return report(
                    evaluator,
                    node.text_range(),
                    "internal error: the pattern was not resolved",
                );
            };
            if holds {
                let matched = read_matched(self, evaluator, operand, resolved.comparison)?;
                let dont_cares = DontCares::of_keyword("case");
                holds =
                    self.match_pattern(evaluator, node, &resolved.pattern, &matched, dont_cares)?;
            } else {
                self.check_skipped_calls(evaluator, operand)?;
            }
            // Even a failed or skipped pattern hides outer names in later
            // terms and the skipped first branch. Only its types are needed.
            if !holds {
                let mut variables = Vec::new();
                resolved.pattern.variables(&resolved.ty, &mut variables);
                for (name, ty) in variables {
                    self.bind_pattern_variable(&name, &ty, None);
                }
            }
        }
        Ok(holds)
    }

    /// Matches one pattern, binding its variables where it matches.
    fn match_pattern(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        node: &SyntaxNode,
        pattern: &Resolved,
        matched: &Matched,
        dont_cares: DontCares,
    ) -> Result<bool, ()> {
        // A whole constant compares with the value as it was read, wider than
        // its type where a constant is. A structure and a variable take the
        // bits the type holds.
        let value = match pattern {
            Pattern::Constant(_) => &matched.value,
            _ => &matched.binding,
        };
        let mut bound = Vec::new();
        let Some(holds) = pattern.matches(value, &matched.ty, dont_cares, &mut bound) else {
            return report(
                evaluator,
                node.text_range(),
                "internal error: the pattern cannot be compared",
            );
        };
        if holds {
            for (name, ty, value) in bound {
                self.bind_pattern_variable(&name, &ty, Some(value));
            }
        }
        Ok(holds)
    }

    /// Checks one arm in its own scope: its variables and its guard.
    pub(super) fn check_match_arm(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        item: &ast::CaseItem,
        ty: &DataType,
    ) -> Result<(), ()> {
        let mut variables = Vec::new();
        Written::of(item)
            .and_then(|pattern| pattern.against(ty))
            .map_err(|error| error.report(evaluator.diags))?
            .variables(ty, &mut variables);
        for (name, ty) in variables {
            self.bind_pattern_variable(&name, &ty, None);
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
        // The selector is read once.
        let selected = read_matched(self, evaluator, selector, comparison)?;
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
            let ran = self.scoped(|frame| {
                let node = item.syntax();
                if !frame.match_pattern(evaluator, node, pattern, &selected, dont_cares)? {
                    return Ok(None);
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

// ---- the predicate of a conditional operator (§12.6.3) ----

/// The variables the patterns of a predicate bind, in the order bound, each
/// with its value where its pattern matched a constant.
#[derive(Default)]
pub(in crate::typing) struct PatternNames(Vec<(String, Binding)>);

impl PatternNames {
    fn bind(&mut self, name: &SyntaxNode, ty: DataType, value: Option<Value>) {
        let binding = Binding::Value { ty, value };
        self.0
            .push((identifier_key(name.text()).to_owned(), binding));
    }
}

/// The pattern variables above the scope of the expression they stand in.
struct PatternScope<'a> {
    parent: &'a dyn Resolver,
    names: &'a PatternNames,
    /// A constant expression sees the names and their types, and no value.
    values: bool,
}

impl PatternScope<'_> {
    /// The latest binding of a name: a later pattern shadows an earlier one.
    fn local(&self, name: &str) -> Option<&Binding> {
        let key = identifier_key(name);
        let mut names = self.names.0.iter().rev();
        names.find_map(|(found, binding)| (found == key).then_some(binding))
    }
}

impl Resolver for PatternScope<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let (name, rest) = path.split_first()?;
        match self.local(name) {
            Some(_) if !rest.is_empty() => None,
            Some(binding) if !self.values => binding.ty().cloned().map(Binding::variable),
            Some(binding) => Some(binding.clone()),
            None => self.parent.lookup(path),
        }
    }

    fn lookup_type(&self, path: &[&str]) -> Option<Binding> {
        match path.first().and_then(|name| self.local(name)) {
            Some(_) => self.lookup(path),
            None => self.parent.lookup_type(path),
        }
    }

    fn enclosing(&self) -> Option<&dyn Resolver> {
        Some(self.parent)
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        match self.local(name) {
            Some(_) => None,
            None => self.parent.reference_error(name, at),
        }
    }

    fn constant_name(&self, name: &str) -> ConstantName {
        match self.local(name) {
            Some(_) => ConstantName::Variable,
            None => self.parent.constant_name(name),
        }
    }

    fn non_value_error(&self, name: &str) -> Option<String> {
        match self.local(name) {
            Some(_) => None,
            None => self.parent.non_value_error(name),
        }
    }

    fn is_hierarchical_receiver(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_hierarchical_receiver(name)
    }

    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        match path.first().and_then(|name| self.local(name)) {
            Some(_) => None,
            None => self.parent.function(path),
        }
    }

    fn is_const_variable(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_const_variable(name)
    }

    fn is_unvalued_local(&self, name: &str) -> bool {
        match self.local(name) {
            Some(binding) => !self.values || matches!(binding, Binding::Value { value: None, .. }),
            None => self.parent.is_unvalued_local(name),
        }
    }

    fn is_net(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_net(name)
    }

    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        self.parent.declaring_scope()
    }

    /// A function the arm calls sees no pattern variable.
    fn declaring_scope_of(&self, function: &ast::FunctionDecl) -> Option<&dyn Resolver> {
        Some(
            self.parent
                .declaring_scope_of(function)
                .unwrap_or(self.parent),
        )
    }
}

impl Evaluator<'_> {
    /// Reads with the pattern variables `names` in scope.
    pub(in crate::typing) fn with_pattern_names<T>(
        &mut self,
        names: &PatternNames,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        if names.0.is_empty() {
            return body(self);
        }
        let (parent, constant_parent) = (self.scope, self.constant_scope);
        let scope = PatternScope {
            parent,
            names,
            values: true,
        };
        let constants = PatternScope {
            parent: constant_parent,
            names,
            values: false,
        };
        self.over_scope(&scope, &constants, body)
    }

    /// The predicate of a conditional operator that holds a `matches` or
    /// terms joined by `&&&`, as a
    /// one-bit value, and the variables its patterns bind, which the first
    /// arm reads. `None` for a condition that is one expression and no `matches`.
    ///
    /// The terms are read in order, up to the first that fails. A term that
    /// is ambiguous does not fail, and leaves the predicate ambiguous unless
    /// a later one fails (§12.6.3, §11.4.11).
    pub(in crate::typing) fn pattern_predicate(
        &mut self,
        condition: &SyntaxElement,
        want: bool,
    ) -> Option<(Evaluated, PatternNames)> {
        let SyntaxElement::Node(condition) = condition else {
            return None;
        };
        let terms = predicate_terms(condition)?;
        let mut names = PatternNames::default();
        match self.predicate_terms_value(&terms, want, &mut names) {
            Ok((bit, two_state)) => Some((flag(bit, two_state), names)),
            Err(()) => Some((Evaluator::poison(), names)),
        }
    }

    fn predicate_terms_value(
        &mut self,
        terms: &[Term],
        want: bool,
        names: &mut PatternNames,
    ) -> Result<(Option<Bit>, bool), ()> {
        // `Some(false)` once a term fails, `None` once one is ambiguous.
        let mut truth = Some(true);
        let mut constant = want;
        let mut two_state = true;
        for term in terms {
            let run = want && truth != Some(false);
            match term {
                Term::Truth(expr) => {
                    let read = self
                        .with_pattern_names(names, |inner| inner.value_of_node(expr, SELF, run));
                    if read.ty == DataType::Error {
                        return Err(());
                    }
                    if !readable_as_truth(&read.ty) {
                        return report(
                            self,
                            expr.text_range(),
                            format!(
                                "a condition shall be integral, real or a string, and this is a {}",
                                read.ty
                            ),
                        );
                    }
                    two_state &= read.operand_two_state();
                    if run {
                        match &read.value {
                            Some(value) => match value.truth() {
                                Some(true) => {}
                                Some(false) => truth = Some(false),
                                None => truth = None,
                            },
                            None => constant = false,
                        }
                    } else if want && !self.check_skipped_term(names, expr) {
                        return Err(());
                    }
                }
                Term::Match {
                    node,
                    operand,
                    pattern,
                } => {
                    let held = self.with_pattern_names(names, |inner| {
                        inner.predicate_match(node, operand, pattern, run)
                    })?;
                    if run {
                        match held.0 {
                            Some(true) => {}
                            Some(false) => truth = Some(false),
                            None => constant = false,
                        }
                    } else if want && !self.check_skipped_term(names, operand) {
                        return Err(());
                    }
                    for (name, ty, value) in held.1 {
                        names.bind(&name, ty, value);
                    }
                }
            }
        }
        // A term that fails decides the predicate, whatever the others are.
        let bit = (constant || (want && truth == Some(false)))
            .then(|| truth.map_or(Bit::X, Bit::from_bool));
        Ok((bit, two_state))
    }

    /// Checks the calls of a term the predicate does not reach.
    fn check_skipped_term(&mut self, names: &PatternNames, expr: &SyntaxNode) -> bool {
        self.with_pattern_names(names, |inner| {
            inner.check_untaken_expression(&SyntaxElement::Node(expr.clone()))
        })
    }

    /// One `matches`: whether it holds, where it is run and what it reads is
    /// a constant, and the variables of its pattern.
    #[allow(clippy::type_complexity)]
    fn predicate_match(
        &mut self,
        node: &SyntaxNode,
        operand: &SyntaxNode,
        pattern: &SyntaxNode,
        run: bool,
    ) -> Result<(Option<bool>, Vec<(SyntaxNode, DataType, Option<Value>)>), ()> {
        let ty = self.value_of_node(operand, SELF, false).ty;
        if ty == DataType::Error {
            return Err(());
        }
        if ty == DataType::Void {
            return report(
                self,
                operand.text_range(),
                "a `matches` needs an expression with a value",
            );
        }
        let pattern = Written::at(pattern)
            .and_then(|pattern| pattern.against(&ty))
            .map_err(|error| error.report(self.diags))?;
        let comparison = match &pattern {
            Pattern::Constant(expr) => {
                if ty.bit_width().is_none() {
                    return report(
                        self,
                        expr.text_range(),
                        format!("a constant pattern requires an integral expression, found {ty}"),
                    );
                }
                let found = pattern_constant_type(&InScope, self, expr)?;
                let Ok(comparison) = CaseComparison::of(&[ty.clone(), found]) else {
                    return report(
                        self,
                        expr.text_range(),
                        "this pattern cannot be compared with its expression",
                    );
                };
                Some(comparison)
            }
            _ => None,
        };
        let mut variables = Vec::new();
        pattern.variables(&ty, &mut variables);
        let resolved = resolve_pattern(&InScope, self, pattern, &ty, comparison)?;
        let unbound = |variables: Vec<(SyntaxNode, DataType)>| {
            let unbound = variables.into_iter().map(|(name, ty)| (name, ty, None));
            unbound.collect::<Vec<_>>()
        };
        if !run {
            return Ok((None, unbound(variables)));
        }
        let errors = self.diags.error_count();
        let matched = read_matched(&InScope, self, operand, comparison);
        let Ok(matched) = matched else {
            // What is no constant gives the predicate no value.
            return if self.diags.error_count() == errors {
                Ok((None, unbound(variables)))
            } else {
                Err(())
            };
        };
        let dont_cares = DontCares::of_keyword("case");
        let value = match resolved {
            Pattern::Constant(_) => &matched.value,
            _ => &matched.binding,
        };
        let mut bound = Vec::new();
        let Some(holds) = resolved.matches(value, &matched.ty, dont_cares, &mut bound) else {
            return report(
                self,
                node.text_range(),
                "internal error: the pattern cannot be compared",
            );
        };
        let bound = if holds {
            let bound = bound.into_iter();
            bound
                .map(|(name, ty, value)| (name, ty, Some(value)))
                .collect()
        } else {
            unbound(variables)
        };
        Ok((Some(holds), bound))
    }
}
