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

use super::{
    has_pattern_or_tagged, report, whole_expression, Flow, Frame, Part, Ran, Target,
    REPEATED_BIT_SELECT,
};
use crate::typing::{
    evaluator::{PatternOrigin, Unwrapped},
    expr::{names_method, selects_one_bit, value_selections, DeclaredSelection, Selected},
    literal::MAX_WIDTH,
    operators::Operand,
    DataType, Evaluator, Sign, Value,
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

/// What an assignment pattern after its type is reported as among the
/// operands, `{T'{a, b}, c} = value`: Annex A.8.5 admits it there, and it
/// is not read yet.
const PATTERN_OPERAND: &str = "an assignment pattern as an operand of a concatenation that is \
                               assigned in a constant function";

/// An operand of a concatenation that is assigned which names no variable,
/// and a replication that stands where the concatenation would.
pub(crate) const NO_VARIABLE: &str = "what a concatenation assigns shall be a variable, a select \
                                      of one or a concatenation of these";

/// An operand that selects what is no part of its variable.
const NOT_A_VARIABLE: &str = "the assignment target shall be a variable";

/// What a concatenation on the left-hand side names.
#[derive(Default)]
pub(crate) struct Operands {
    /// The variables it assigns, in source order.
    pub(crate) variables: Vec<ast::PathExpr>,
    /// The operands that are not read yet, each a streaming concatenation
    /// or an assignment pattern after its type, with what it is reported
    /// as. The first is reported where the statement runs; the variables
    /// beside it are checked wherever the statement stands.
    pub(crate) unread: Vec<(SyntaxNode, &'static str)>,
}

/// The variables a concatenation on the left-hand side names, a
/// concatenation among its operands giving its own (Annex A.8.5). A
/// replication, a literal, a call, a pattern without a type or any other
/// expression names no variable to assign, and is the error given with its
/// place. So does a select of a concatenation, `{a, b}[3:0]`, which is a
/// value (IEEE 1800-2017 Annex A.8.4).
pub(crate) fn concat_target_operands(concat: &ast::Concat) -> Result<Operands, TextRange> {
    let mut operands = Operands::default();
    let mut pending = vec![concat.syntax().clone()];
    while let Some(operand) = pending.pop() {
        // The operand as it is written: parentheses around a name are no
        // part of a left-hand side (Annex A.8.5).
        let Unwrapped::Node(inner) = Evaluator::unwrap(&operand) else {
            return Err(operand.text_range());
        };
        if let Some(path) = ast::PathExpr::cast(inner.clone()) {
            operands.variables.push(path);
        } else if let Some(nested) = ast::Concat::cast(inner.clone()) {
            let start = pending.len();
            pending.extend(nested.operands());
            if pending.len() == start || inner.child_node(SyntaxKind::SELECT).is_some() {
                return Err(operand.text_range());
            }
            pending[start..].reverse();
        } else if inner.kind() == SyntaxKind::STREAM_CONCAT {
            operands.unread.push((operand, STREAM_TARGET));
        } else if inner.kind() == SyntaxKind::TYPED_ASSIGN_PATTERN {
            operands.unread.push((operand, PATTERN_OPERAND));
        } else {
            return Err(operand.text_range());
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
/// of a two-state type where every operand is of one, as the concatenation
/// is where it is read (§11.4.12). The type decides which type key of an
/// assignment pattern on the right-hand side names its bits (§10.9.1).
pub(crate) fn concat_target_type(width: u32, two_state: bool) -> DataType {
    DataType::vector_of(width, Sign::Unsigned, two_state)
}

/// The type of a concatenation that is assigned in a statement that is
/// typed and not run.
pub(super) enum TargetType {
    Sized(DataType),
    /// A bound that is not read gives the width, or an operand that is not
    /// read yet has a part in it.
    Unsized {
        /// The type of one bit.
        bit: DataType,
        /// The bits it has whatever that width is.
        at_least: u32,
    },
}

/// What the indices and the bounds in a left-hand side are checked by where
/// the statement may not run.
#[derive(Default)]
pub(super) struct Indices {
    /// The variables with a pattern in an index. What is selected gives the
    /// index its type, so these are typed whole.
    pub(super) patterned: Vec<SyntaxNode>,
    /// The indices and the bounds of the others, which hold the calls to
    /// check. Their selects are not typed.
    pub(super) plain: Vec<SyntaxNode>,
}

/// The indices and the bounds written in a left-hand side.
pub(super) fn index_expressions(target: &SyntaxNode) -> Indices {
    let mut found = Indices::default();
    let mut pending = vec![target.clone()];
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::TYPE_EXPR {
            // The operand of a type reference is not evaluated.
        } else if node.kind() == SyntaxKind::PATH_EXPR && has_pattern_or_tagged(&node) {
            found.patterned.push(node);
        } else if node.kind() == SyntaxKind::SELECT {
            found.plain.extend(node.children());
        } else if ast::Call::cast(node.clone()).is_some() {
            // The size of the slices of a stream can call a function.
            found.plain.push(node);
        } else {
            let start = pending.len();
            pending.extend(node.children());
            pending[start..].reverse();
        }
    }
    found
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

impl Evaluator<'_> {
    /// Checks that what an operand of a concatenation that is assigned
    /// selects in its variable, which is of type `ty`, is a part of the
    /// variable and of an integral type. The declared types alone decide
    /// it: no index is read, since a condition that guards the statement
    /// can guard its indices too. Gives the type of what the operand takes,
    /// and whether its width is known, which it is not where only a bound
    /// that is not read gives it. `Err` when the operand was reported.
    pub(super) fn check_concat_operand(
        &mut self,
        operand: &ast::PathExpr,
        mut ty: DataType,
    ) -> Result<(DataType, bool), ()> {
        let range = operand.syntax().text_range();
        // A bit select leaves one bit, which no select writes again. A slice
        // has no member, and one of a queue is a value of its own, of which
        // nothing is selected to be written.
        let mut bit = false;
        let mut slice = false;
        let mut sized = true;
        for step in value_selections(operand.syntax(), 1) {
            let step = step.map_err(|(at, message)| self.diags.error(at, message))?;
            let member = step.kind() == SyntaxKind::PATH_NAME;
            // The value of a method, as `q.size`, is no variable.
            if names_method(&ty, &step) || (slice && (member || ty.array().is_some())) {
                return report(self, range, NOT_A_VARIABLE);
            }
            if bit && !member {
                return report(self, step.text_range(), REPEATED_BIT_SELECT);
            }
            bit = false;
            slice = false;
            sized = true;
            if member {
                ty = match self.member_selection(&ty, &step).map_err(|_| ())? {
                    Selected::Member(_, member) | Selected::Bits(_, member) => member,
                    _ => return Err(()),
                };
                continue;
            }
            let packed = ty.is_integral();
            ty = match self.declared_selection(&ty, &step).map_err(|_| ())? {
                DeclaredSelection::One(selected) => selected,
                DeclaredSelection::Slice(selected) => {
                    slice = true;
                    selected
                }
                DeclaredSelection::Unsized(selected) => {
                    slice = true;
                    sized = false;
                    selected
                }
                DeclaredSelection::FixedSlice => return report(self, range, NOT_A_VARIABLE),
            };
            // A select whose width is not known may leave more than one bit.
            bit = packed && sized && selects_one_bit(&ty);
        }
        if ty != DataType::Error && !ty.is_integral() {
            return report(self, range, not_integral(operand.syntax().text(), &ty));
        }
        Ok((ty, sized))
    }

    /// Types variables with a pattern in an index, in a statement that may
    /// not run: each index in the type its select gives it, and no bound
    /// read that a condition can guard.
    pub(super) fn check_patterned_indices(&mut self, variables: &[SyntaxNode]) {
        let enclosing = std::mem::replace(&mut self.unread_bounds, true);
        for variable in variables {
            self.type_of(variable);
        }
        self.unread_bounds = enclosing;
    }

    /// Checks the source of an assignment to a concatenation whose width is
    /// not read. The target is integral at every width, so a source of
    /// another kind of type is an error here too. `bit` is the type of one
    /// bit of the target, which has `at_least` that many.
    pub(super) fn check_unsized_assignment(
        &mut self,
        value: &SyntaxNode,
        bit: &DataType,
        at_least: u32,
    ) {
        let origin = PatternOrigin::UnreadWidth { at_least };
        self.query(|this| {
            if this
                .assignment_pattern_in(value, Some(bit), false, origin)
                .is_some()
            {
                return;
            }
            let ty = this.assignment_source(value, Some(bit), false, origin).ty;
            if bit.incompatible_assignment_from(&ty) {
                let text = value.text();
                this.diags.error(
                    value.text_range(),
                    format!(
                        "`{text}` is a value of type `{ty}`, and the target is a concatenation, \
                         which has an integral type"
                    ),
                );
            }
        });
    }

    /// [`Self::check_unsized_assignment`] for `{a, b} op= value`.
    pub(super) fn check_unsized_operator(
        &mut self,
        operator: SyntaxKind,
        target: &SyntaxNode,
        value: &SyntaxNode,
        bit: &DataType,
    ) {
        let ty = self.type_of(value);
        if ty == DataType::Error {
            return;
        }
        if !ty.is_integral() && !ty.is_real() {
            self.diags.error(
                target.text_range().cover(value.text_range()),
                format!(
                    "{} needs integral or real operands, not a concatenation and `{ty}`",
                    operator.name()
                ),
            );
            return;
        }
        let left = Operand::Value(bit, None, target.text_range());
        let right = Operand::Value(&ty, None, value.text_range());
        let _ = self.assignment_operator(operator, left, right, bit, false);
    }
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
    /// No call in an index runs twice, and the position the index gave is
    /// judged against the elements the array holds when the operand is read
    /// or written: an index of a later operand can pop the queue an earlier one
    /// selects from, and the write of an earlier operand can append the
    /// element a later one names.
    ///
    /// An operand whose index names no element takes nothing, and the bits
    /// that were its own are dropped: a write through an invalid index does
    /// nothing (IEEE 1800-2017 §7.4.6). An operator or a step reads it as
    /// an expression does.
    pub(super) fn assign_concat(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        concat: &ast::Concat,
        update: Update<'_>,
    ) -> Ran {
        let at = concat.syntax().text_range();
        let operands = match concat_target_operands(concat) {
            Ok(operands) => operands,
            Err(range) => return report(evaluator, range, NO_VARIABLE),
        };
        if let Some((operand, construct)) = operands.unread.first() {
            evaluator
                .diags
                .unsupported(operand.text_range(), *construct);
            return Err(());
        }
        let operands = operands.variables;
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
        let whole = concat_target_type(total, pieces.iter().all(|piece| piece.ty.is_two_state()));
        if !plain {
            self.refit_pieces(evaluator, &mut pieces)?;
        }
        let new = match update {
            Update::Plain(value) => self.value_of(evaluator, value, Some(&whole))?,
            Update::Operator(operator, value) => {
                // The concatenation is read before a pop that is the whole
                // right-hand side removes an element (§7.10.2), as the
                // left-hand side of any compound assignment is.
                let current = self.concat_value(evaluator, &pieces, &whole)?;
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
                let current = self.concat_value(evaluator, &pieces, &whole)?;
                let one = Value::int(1, whole.bit_width().unwrap_or(total), Sign::Unsigned);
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
        // computed from `$` names (§7.10.1). What `$` names is settled
        // before the first write, which can append an element.
        self.refit_pieces(evaluator, &mut pieces)?;
        for piece in &mut pieces {
            self.settle(evaluator, &piece.name, &mut piece.path)?;
        }
        let mut above = total;
        for piece in &mut pieces {
            let low = above - piece.width;
            // An operand can hold no bits, as a tagged union of one `void`
            // member does (§7.3.2), and then takes none.
            let taken = if piece.width == 0 {
                Vec4::zero(0)
            } else {
                bits.part_select(above - 1, low).ok_or(())?
            };
            above = low;
            // The write before this one can have given the element a place.
            self.fit(evaluator, &piece.name, &piece.steps, &mut piece.path, false)?;
            if !piece.path.reaches() {
                continue;
            }
            let value = Value::from_bits(taken, Sign::Unsigned).convert_to(&piece.ty);
            self.store(evaluator, &piece.name, &piece.path, value, piece.range)?;
        }
        Ok(Flow::Next)
    }

    /// Checks the operands of a concatenation that is assigned in a
    /// statement that may not run, by their declared types alone. `Err`
    /// when an operand was reported.
    pub(super) fn check_concat_types(
        &self,
        evaluator: &mut Evaluator<'_>,
        concat: &ast::Concat,
    ) -> Result<(), ()> {
        // What names no variable was reported with the names of the body.
        let operands = concat_target_operands(concat).map_err(|_| ())?;
        for operand in &operands.variables {
            if let Some(ty) = operand.name().and_then(|name| self.declared(name)) {
                evaluator.check_concat_operand(operand, ty)?;
            }
        }
        Ok(())
    }

    /// Fits every operand to the arrays the variables hold now.
    fn refit_pieces(&self, evaluator: &mut Evaluator<'_>, pieces: &mut [Piece]) -> Result<(), ()> {
        for piece in pieces {
            self.read(evaluator, |inner| {
                self.refit(inner, &piece.name, &piece.steps, &mut piece.path)
            })?;
        }
        Ok(())
    }

    /// Gives each `$` of the path that is an index alone the position of
    /// the last element the queue holds now, which the writes of the other
    /// operands do not change.
    fn settle(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        path: &mut Target,
    ) -> Result<(), ()> {
        for depth in 0..path.parts.len() {
            let Part::Last { ty, .. } = &path.parts[depth] else {
                continue;
            };
            let ty = ty.clone();
            let len = self.variable_array_len(evaluator, name, &path.parts[..depth])?;
            path.parts[depth] = match len.and_then(|len| len.checked_sub(1)) {
                Some(last) => Part::Element(last),
                None => Part::Missing(None, ty),
            };
        }
        Ok(())
    }

    /// The value the operands hold, joined as the concatenation reads them:
    /// one unsigned vector, the first operand in its most significant bits.
    fn concat_value(
        &self,
        evaluator: &mut Evaluator<'_>,
        pieces: &[Piece],
        whole: &DataType,
    ) -> Result<Value, ()> {
        let mut parts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            if piece.width == 0 {
                // An operand that holds no bits gives none.
                continue;
            }
            // An index that names no element reads a default: the one a
            // pattern gave an associative array, or that of the type.
            let value = self.selected_value(evaluator, &piece.name, &piece.path, piece.range)?;
            let bits = value
                .convert_to(&concat_target_type(piece.width, false))
                .bits()
                .cloned()
                .ok_or(())?;
            parts.push(bits);
        }
        let references: Vec<&Vec4> = parts.iter().collect();
        let joined = Value::from_bits(Vec4::concat(&references), Sign::Unsigned);
        Ok(joined.convert_to(whole))
    }
}
