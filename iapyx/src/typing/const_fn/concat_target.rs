//! A concatenation as the target of an assignment in a constant function
//! (IEEE 1364-2005 §9.2, §5.1.14, Annex A.8.5; IEEE 1800-2017 §10.4.1,
//! §11.4.12, Annex A.8.5): `{a, b[1:0], {c, d}} = value`.
//!
//! The operands are variables of the function, selects of them and
//! concatenations of these. Together they are one unsigned vector as wide
//! as the sum of their widths, which the right-hand side is read in the
//! width of as that of any assignment is (§5.4.1; §11.6.1). The first
//! operand takes the most significant bits and each one after it the bits
//! below, converted to its own type as an assignment to it converts them.

use super::{report, whole_expression, Flow, Frame, Ran, Target};
use crate::typing::{
    evaluator::Unwrapped, literal::MAX_WIDTH, operators::Operand, DataType, Evaluator, Sign, Value,
};
use iapyx_syntax::{
    ast::{self, AstNode},
    SyntaxElement, SyntaxKind, SyntaxNode, TextRange,
};
use iapyx_value::Vec4;

/// What a streaming concatenation on the left-hand side is reported as: it
/// takes the right-hand side apart by other rules (§11.4.14.3), which are
/// not read yet.
pub(super) const STREAM_TARGET: &str =
    "a streaming concatenation as the target of an assignment in a constant function";

/// An operand of a concatenation that is assigned which names no variable,
/// and a replication that stands where the concatenation would.
pub(super) const NO_VARIABLE: &str = "what a concatenation assigns shall be a variable, a select \
                                      of one or a concatenation of these";

/// An operand of a concatenation that is assigned which no operand of one
/// can be, and how it is reported.
pub(crate) enum Refused {
    /// An error of the language at the operand.
    Error(TextRange, &'static str),
    /// A construct that is not read yet.
    Unsupported(TextRange, &'static str),
}

/// The variables a concatenation on the left-hand side names, in source
/// order, a concatenation among its operands giving its own (Annex A.8.5).
/// A replication, a literal, a call or any other expression names no
/// variable to assign.
pub(crate) fn concat_target_operands(concat: &ast::Concat) -> Result<Vec<ast::PathExpr>, Refused> {
    let mut operands = Vec::new();
    let mut pending: Vec<SyntaxNode> = concat.operands().collect();
    if pending.is_empty() {
        return Err(Refused::Error(concat.syntax().text_range(), NO_VARIABLE));
    }
    pending.reverse();
    while let Some(operand) = pending.pop() {
        // The operand as it is written: parentheses around a name are no
        // part of a left-hand side (Annex A.8.5).
        let Unwrapped::Node(inner) = Evaluator::unwrap(&operand) else {
            return Err(Refused::Error(operand.text_range(), NO_VARIABLE));
        };
        if let Some(path) = ast::PathExpr::cast(inner.clone()) {
            operands.push(path);
        } else if let Some(nested) = ast::Concat::cast(inner.clone()) {
            let start = pending.len();
            pending.extend(nested.operands());
            if pending.len() == start {
                return Err(Refused::Error(operand.text_range(), NO_VARIABLE));
            }
            pending[start..].reverse();
        } else if inner.kind() == SyntaxKind::STREAM_CONCAT {
            return Err(Refused::Unsupported(operand.text_range(), STREAM_TARGET));
        } else {
            return Err(Refused::Error(operand.text_range(), NO_VARIABLE));
        }
    }
    Ok(operands)
}

/// The message for an operand of a concatenation that is assigned whose
/// type has no bits to take: a real, a string or an unpacked value.
pub(crate) fn not_integral(text: &str, ty: &DataType) -> String {
    format!(
        "an operand of a concatenation that is assigned shall be of an integral type, and \
         `{text}` has type `{ty}`"
    )
}

/// The message for a concatenation that is assigned whose operands hold
/// more bits than a constant value may.
pub(crate) fn too_wide(total: u64) -> String {
    format!(
        "the concatenation that is assigned is {total} bits wide, exceeding the constant value \
         limit of {MAX_WIDTH} bits"
    )
}

/// The vector a concatenation of `width` bits is as a target: unsigned, and
/// of a four-state type, so that each operand converts the bits it takes to
/// its own state.
pub(crate) fn concat_target_type(width: u32) -> DataType {
    DataType::vector(width, Sign::Unsigned)
}

/// What an assignment gives its concatenation.
pub(super) enum Update<'a> {
    /// `{a, b} = value`.
    Plain(&'a SyntaxNode),
    /// `{a, b} op= value`, the concatenation being the left operand.
    Operator(SyntaxKind, &'a SyntaxNode),
    /// `{a, b}++` or `{a, b}--`, by the operator that adds or subtracts.
    Step(SyntaxKind),
}

/// One operand of the concatenation: the variable, what is selected in it,
/// and the type and the width of what it takes.
struct Piece {
    name: String,
    steps: Vec<SyntaxNode>,
    ty: DataType,
    path: Target,
    width: u32,
    range: TextRange,
}

impl Frame<'_> {
    /// Assigns a concatenation. Each operand is resolved in source order
    /// before the right-hand side is read, as the left-hand side of any
    /// assignment is, so an index names the element it named then, fitted
    /// to a queue a pop on the right-hand side has shortened. The value is
    /// read once in the width of the concatenation and then given out from
    /// the left, each operand written in turn: where two operands name the
    /// same bits, the one written later in the source holds them.
    ///
    /// An operand whose index names no element takes nothing, and the bits
    /// that were its own are dropped: a write through an invalid index does
    /// nothing (IEEE 1800-2017 §7.4.6). For an operator or a step it reads
    /// as the default of its type.
    pub(super) fn assign_concat(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        concat: &ast::Concat,
        update: Update<'_>,
    ) -> Ran {
        let at = concat.syntax().text_range();
        let operands = match concat_target_operands(concat) {
            Ok(operands) => operands,
            Err(Refused::Error(range, message)) => return report(evaluator, range, message),
            Err(Refused::Unsupported(range, construct)) => {
                evaluator.diags.unsupported(range, construct);
                return Err(());
            }
        };
        // Without an operator nothing reads what an operand names, so a
        // member that is not active or a `$` that names no element is an
        // error only if it is still so at the write.
        let plain = matches!(update, Update::Plain(_));
        let mut pieces = Vec::with_capacity(operands.len());
        let mut total = 0u64;
        for operand in &operands {
            let range = operand.syntax().text_range();
            let (name, steps) = self.variable_of(evaluator, operand)?;
            let (ty, path) = self.read(evaluator, |inner| {
                self.selection_path(inner, &name, &steps, plain)
            })?;
            let Some(width) = ty.bit_width().filter(|_| ty.is_integral()) else {
                return report(evaluator, range, not_integral(operand.syntax().text(), &ty));
            };
            total += u64::from(width);
            pieces.push(Piece {
                name,
                steps,
                ty,
                path,
                width,
                range,
            });
        }
        let total = match u32::try_from(total) {
            Ok(total) if total <= MAX_WIDTH => total,
            _ => return report(evaluator, at, too_wide(total)),
        };
        let whole = concat_target_type(total);
        let new = match update {
            Update::Plain(value) => self.value_of(evaluator, value, Some(&whole))?,
            Update::Operator(operator, value) => {
                // The concatenation is read before a pop that is the whole
                // right-hand side removes an element (§7.10.2), as the
                // left-hand side of any compound assignment is.
                let current = self.concat_value(evaluator, &pieces)?;
                let popped = match whole_expression::<ast::Call>(value) {
                    Some(call) => self.pop_call(evaluator, &call)?,
                    None => None,
                };
                let left = Operand::Value(&whole, Some(&current), at);
                if let Some((popped, popped_type)) = popped {
                    let right = Operand::Value(&popped_type, Some(&popped), value.text_range());
                    self.read(evaluator, |inner| {
                        inner.assignment_operator(operator, left, right, &whole, true)
                    })?
                    .ok_or(())?
                } else {
                    let rhs = SyntaxElement::Node(value.clone());
                    self.read(evaluator, |inner| {
                        inner.assignment_operator(
                            operator,
                            left,
                            Operand::Expression(&rhs),
                            &whole,
                            true,
                        )
                    })?
                    .ok_or(())?
                }
            }
            Update::Step(operator) => {
                let current = self.concat_value(evaluator, &pieces)?;
                let one = Value::from_bits(Vec4::from_u64(total, 1), Sign::Unsigned);
                evaluator
                    .assignment_operator(
                        operator,
                        Operand::Value(&whole, Some(&current), at),
                        Operand::Value(&whole, Some(&one), at),
                        &whole,
                        true,
                    )?
                    .ok_or(())?
            }
        };
        // The value is of the vector's type already; the conversion holds
        // the width the operands are counted from whatever gave the value.
        let new = new.convert_to(&whole);
        let bits = new.bits().ok_or(())?;
        // A pop on the right-hand side can change the element an index
        // computed from `$` names (§7.10.1).
        for piece in &mut pieces {
            self.read(evaluator, |inner| {
                self.refit(inner, &piece.name, &piece.steps, &mut piece.path)
            })?;
        }
        let mut above = total;
        for piece in &pieces {
            let low = above - piece.width;
            let taken = bits.part_select(above - 1, low).ok_or(())?;
            above = low;
            if !piece.path.reaches() {
                continue;
            }
            let value = Value::from_bits(taken, Sign::Unsigned).convert_to(&piece.ty);
            self.store(evaluator, &piece.name, &piece.path, value, piece.range)?;
        }
        Ok(Flow::Next)
    }

    /// The value the operands hold, joined as the concatenation reads them:
    /// one unsigned vector, the first operand in its most significant bits.
    fn concat_value(&self, evaluator: &mut Evaluator<'_>, pieces: &[Piece]) -> Result<Value, ()> {
        let mut parts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let value = if piece.path.reaches() {
                self.selected_value(evaluator, &piece.name, &piece.path, piece.range)?
            } else if let Some(default) = Value::initial(&piece.ty) {
                // An invalid array index reads the element type's default.
                default
            } else {
                return report(
                    evaluator,
                    piece.range,
                    "the left-hand side of the assignment is not a value",
                );
            };
            let bits = value
                .convert_to(&concat_target_type(piece.width))
                .bits()
                .cloned()
                .ok_or(())?;
            parts.push(bits);
        }
        let references: Vec<&Vec4> = parts.iter().collect();
        Ok(Value::from_bits(Vec4::concat(&references), Sign::Unsigned))
    }
}
