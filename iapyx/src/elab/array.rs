//! The ports and the terminals of an instance array (IEEE 1364-2005 clause
//! 7, §12.1; IEEE 1800 §23.3.3, §28.3.6). An actual is as wide as the port,
//! and every element takes it whole, or as wide as the port times the
//! elements, and each takes its share: the element of the left bound as
//! written takes the most significant bits. An actual of another width is
//! an error. In SystemVerilog an unpacked array can also be broadcast to
//! a module's array port or split by element, left to left (IEEE 1800
//! §23.3.3.5). The unpacked shape and element type of a port of a single
//! module instance are checked here too.

use iapyx_syntax::{ast, SyntaxKind::SELECT, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use super::plan::{self, ArrayElement};
use super::{Ctx, DefId, Elaborator, PortExpression};
use crate::design::{
    Callee, Code, Const, Dim, Expr, ExprId, ExprKind, Loc, ObjectId, Port, Section, Select,
};
use crate::typing::value::convert_string_bits;
use crate::typing::{ArrayDimension, ArrayType, DataType, Range};

/// The type the bound port expression receives from each instance's share.
pub(super) enum PortShape {
    /// No unpacked dimensions, even when the value has no integral width.
    NonArray(Option<u64>),
    Unpacked(ArrayType),
}

/// A port needs a valid range to split. A gate or primitive terminal
/// reports the range even if it falls outside the declaration.
enum ArrayUse {
    Port,
    Terminal,
}

/// A slice can have a known type even when its first index varies at run time.
struct UnpackedActual {
    ty: ArrayType,
    /// The expression and its range to index when splitting the outer dimension.
    indexed: Option<(ExprId, Range)>,
}

/// What an element of an instance array connects to a port.
#[derive(Debug)]
pub(super) enum Share {
    /// The actual as written: every element takes it whole.
    Whole,
    /// The element's share of an actual as wide as the whole array.
    Part(ExprId),
    /// The bits the actual holds are not read; the port is left unconnected.
    Unconnected,
    /// The actual is as wide neither as the port nor as the whole array: an
    /// error of the design, and the port is left unconnected. The bits the
    /// actual holds.
    Mismatch(u64),
}

/// The bits an actual as wide as the port times the elements of an
/// instance array holds.
pub(super) fn whole(width: u64, element: &ArrayElement) -> u64 {
    width.saturating_mul(element.count as u64)
}

impl Elaborator<'_> {
    /// The share of `actual` the `element` of an instance array takes for a
    /// port of `width` bits.
    pub(super) fn array_share(
        &mut self,
        actual: ExprId,
        width: u64,
        element: &ArrayElement,
        loc: Loc,
    ) -> Share {
        if matches!(
            self.design().expr(actual).kind,
            ExprKind::Const(Const::Fill(_))
        ) {
            // An unbased literal is as wide as the port it is given to, so
            // every element takes it whole (IEEE 1800 §5.7.1).
            return Share::Whole;
        }
        let Some(found) = self.connection_width(actual) else {
            // An actual that was reported where it stands, an expression
            // elaboration could not read or a call of a task or of a
            // function declared `void`, gives nothing to split, and the
            // connection says nothing more of it.
            if self.reported_already(actual) {
                return Share::Unconnected;
            }
            return self.unread(actual, loc);
        };
        if found == width {
            return Share::Whole;
        }
        if found != whole(width, element) || element.ordinal >= element.count {
            return Share::Mismatch(found);
        }
        // The element of the left bound as written is the first, and takes
        // the most significant bits of the actual.
        let low = width * (element.count - 1 - element.ordinal) as u64;
        match self.array_part(actual, low, width, loc) {
            Some(part) => Share::Part(part),
            None => self.unread(actual, loc),
        }
    }

    /// Validate select operands before broadcasting or splitting an actual.
    /// A runtime selector is allowed on an input, but its type must be
    /// integral (IEEE 1364-2005 §5.2.1; IEEE 1800 §11.5.1).
    pub(super) fn validate_array_actual(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        actual: ExprId,
    ) -> bool {
        if let Some(object) = self.selected_scalar(actual) {
            let name = &self.design().object(object).name;
            self.error(
                Code::Connection,
                self.design().expr(actual).loc,
                format!("cannot select from scalar `{name}`"),
            );
            return false;
        }

        // Read nested selectors first, so a bad index inside another
        // index is reported at the operand that caused the error.
        let selects: Vec<_> = node
            .descendants()
            .filter(|node| node.kind() == SELECT)
            .collect();
        for select in selects.iter().rev() {
            for operand in ast::exprs(select) {
                let ty = self.with_expression_site(ctx, self.loc(&operand), |site| {
                    plan::expression_type_resolved(
                        self.hierarchy,
                        ctx.plan_scope,
                        &operand,
                        site,
                        plan::Lowered {
                            fixed_slices: &self.fixed_slices,
                            ..plan::Lowered::default()
                        },
                    )
                });
                if !ty.is_ok_and(|ty| ty.is_integral()) {
                    self.error(
                        Code::Connection,
                        self.loc(&operand),
                        "an instance-array select requires an integral index or bound".to_owned(),
                    );
                    return false;
                }
            }
        }
        // The declared result supplies the width independently of whether
        // each argument is assignment-compatible with its formal (§13.5).
        let check_arguments = self
            .design()
            .walk_expr(actual)
            .any(|expr| match &expr.kind {
                ExprKind::Call {
                    callee: Callee::Function(_),
                    ..
                } => true,
                ExprKind::Call { .. } => !self.fixed_slices.is_empty(),
                _ => false,
            });
        if check_arguments {
            // Binding already diagnoses missing arguments, tasks and void calls.
            if self.reported_in_apart_from_selects(self.loc(node)) {
                return false;
            }
            if let Err(errors) =
                self.expression_query(ctx, &[actual], node, |evaluator| evaluator.type_of(node))
            {
                for error in errors {
                    self.error(
                        Code::Assignment,
                        error.loc.unwrap_or(self.loc(node)),
                        error.message,
                    );
                }
                return false;
            }
        }
        true
    }

    /// A driven bit or indexed part select must identify its destination
    /// before the connection is distributed. Follow the written objects
    /// through selects and concatenations, without a frame per select.
    pub(super) fn unresolved_destination_select(&self, expr: ExprId) -> Option<ExprId> {
        let mut pending = vec![expr];
        while let Some(expr) = pending.pop() {
            match &self.design().expr(expr).kind {
                ExprKind::Select {
                    select:
                        Select::Bit(index)
                        | Select::Up { base: index, .. }
                        | Select::Down { base: index, .. },
                    ..
                } if self.design_constant(*index).is_none() => return Some(expr),
                ExprKind::Select { base, .. } => pending.push(*base),
                ExprKind::Concat(parts) => pending.extend(parts.iter().rev().copied()),
                _ => {}
            }
        }
        None
    }

    /// An explicit select requires an indexable declaration, including when
    /// the select is nested in a concatenation, index or replication count.
    fn selected_scalar(&self, expr: ExprId) -> Option<ObjectId> {
        let design = self.design();
        for expr in design.walk_expr(expr) {
            let ExprKind::Select { base, .. } = expr.kind else {
                continue;
            };
            let ExprKind::Ref(object) = design.expr(base).kind else {
                continue;
            };
            if self.is_scalar_object(object) {
                return Some(object);
            }
        }
        None
    }

    /// Whether the actual `actual` was reported where it stands, so that
    /// the connection reports nothing of it: an expression elaboration
    /// could not read, or a call lowered where an expression is read of a
    /// task or of a function declared `void`, which gives no value (IEEE
    /// 1800 §13.4.1) and was refused at the call.
    fn reported_already(&self, actual: ExprId) -> bool {
        match &self.design().expr(actual).kind {
            ExprKind::Unsupported => true,
            ExprKind::Call {
                callee: Callee::Function(id),
                ..
            } => self.function_result(*id).is_none(),
            _ => false,
        }
    }

    fn unread(&mut self, actual: ExprId, loc: Loc) -> Share {
        // An invalid operand inside the actual already says why it cannot
        // be split.
        if self.reported_in_apart_from_selects(self.design().expr(actual).loc) {
            return Share::Unconnected;
        }
        let text = self.design().expr_text(actual);
        self.unsupported(
            Section::InstanceArrays,
            loc,
            &format!("an actual of an instance array of another kind, `{text}`"),
        );
        Share::Unconnected
    }

    /// The bits an actual holds, counted from its least significant bit;
    /// `None` for an expression whose width elaboration does not read.
    pub(super) fn connection_width(&self, expr: ExprId) -> Option<u64> {
        let design = self.design();
        match &design.expr(expr).kind {
            ExprKind::Const(Const::Int { value, .. }) => Some(u64::from(value.width())),
            // Each decoded byte has eight bits. The empty literal stands
            // for one zero byte (IEEE 1364-2005 §2.6.1; IEEE 1800 §5.9).
            ExprKind::Const(Const::Str(bytes)) => (bytes.len().max(1) as u64).checked_mul(8),
            // An unbased literal inside a concatenation or replication is
            // self-determined: one bit (IEEE 1800 §5.7.1).
            ExprKind::Const(Const::Fill(_)) => Some(1),
            ExprKind::Ref(object) => {
                let ty = design.r#type(design.object(*object).ty);
                (!ty.is_error() && ty.unpacked.is_empty())
                    .then_some(ty.width())
                    .flatten()
            }
            ExprKind::Select { base, select } => {
                // Only a single vector has one bit at each declared index.
                // A word or a multidimensional slice takes its typed width.
                let Some((_, range)) = self.vector_object(*base) else {
                    return self.array_types.get(&expr)?.bit_width().map(u64::from);
                };
                match select {
                    Select::Bit(_) => Some(1),
                    Select::Up { base, width } | Select::Down { base, width }
                        if self.design_constant(*base).is_none() =>
                    {
                        // The width is independent of the position of the
                        // indexed part select.
                        u64::try_from(self.design_constant(*width)?)
                            .ok()
                            .filter(|width| *width > 0)
                    }
                    _ => self.select_offset(range, select).map(|(_, width)| width),
                }
            }
            ExprKind::Concat(parts) => self.parts_width(parts),
            ExprKind::Replicate { count, parts } => {
                let count = u64::try_from(self.design_constant(*count)?).ok()?;
                count.checked_mul(self.parts_width(parts)?)
            }
            // A function's result has its declared width even when an
            // argument is a slice of an unpacked array (IEEE 1800 §13.4).
            ExprKind::Call {
                callee: Callee::Function(_),
                ..
            } => self.stored_type(expr)?.bit_width().map(u64::from),
            ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Conditional { .. }
            | ExprKind::Cast { .. }
            | ExprKind::Call { .. } => self.array_types.get(&expr)?.bit_width().map(u64::from),
            _ => None,
        }
    }

    fn parts_width(&self, parts: &[ExprId]) -> Option<u64> {
        parts.iter().try_fold(0u64, |width, part| {
            width.checked_add(self.connection_width(*part)?)
        })
    }

    /// Literals carry their own type. Other constant operands were evaluated
    /// in their original scope during expression lowering.
    pub(super) fn design_constant(&self, expr: ExprId) -> Option<i128> {
        match &self.design().expr(expr).kind {
            ExprKind::Const(Const::Int { value, signed }) => plan::Value::Int(
                value.clone(),
                if *signed {
                    Sign::Signed
                } else {
                    Sign::Unsigned
                },
            )
            .to_i128(),
            ExprKind::Const(Const::Fill(Bit::Zero)) => Some(0),
            ExprKind::Const(Const::Fill(Bit::One)) => Some(1),
            _ => self.folded_operands.get(&expr).copied(),
        }
    }

    /// The `width` bits of `actual` from `low` above its least significant
    /// bit, as Verilog writes them; `None` for an actual whose bits
    /// elaboration does not read.
    fn array_part(&mut self, actual: ExprId, low: u64, width: u64, loc: Loc) -> Option<ExprId> {
        match &self.design().expr(actual).kind {
            ExprKind::Ref(object) => {
                let object = *object;
                if self.bit_range(object).is_some() {
                    return self.vector_part(object, actual, low, width, loc);
                }
                // A multidimensional packed name takes its share as a
                // select of its elements by their declared indices, as a
                // slice of one does.
                let ty = self.design().r#type(self.design().object(object).ty);
                let dims = ty.packed.clone();
                self.dims_share(actual, &dims, ty.width()?, low, width, loc)
            }
            ExprKind::Select { base, select } => {
                let base = *base;
                let Some((object, range)) = self.vector_object(base) else {
                    return self.select_share(actual, low, width, loc);
                };
                // A complete select already names the share, even if its
                // index is a process expression.
                if low == 0 && self.connection_width(actual) == Some(width) {
                    return Some(actual);
                }
                if matches!(
                    select,
                    Select::Up { base, .. } | Select::Down { base, .. }
                        if self.design_constant(*base).is_none()
                ) {
                    // A vector part select yields a zero-based descending
                    // vector. Slice that result so the base expression and
                    // its out-of-range behavior stay intact.
                    return self.vector_share(actual, low, width, loc);
                }
                let (select_low, select_width) = self.select_offset(range, select)?;
                if low.checked_add(width)? > select_width {
                    return None;
                }
                self.vector_part(object, base, select_low.checked_add(low)?, width, loc)
            }
            ExprKind::Concat(parts) => self.parts_share(&parts.clone(), low, width, loc),
            ExprKind::Replicate { parts, .. } => {
                let parts = parts.clone();
                let one = self.parts_width(&parts)?;
                if one == 0 {
                    return None;
                }
                // The replicas the share reaches, each a copy of the parts.
                let mut found = Vec::new();
                for replica in low / one..=(low + width - 1) / one {
                    let offset = replica * one;
                    let from = low.max(offset);
                    let to = (low + width).min(offset + one);
                    found.push(self.parts_share(&parts, from - offset, to - from, loc)?);
                }
                self.concatenation(found, loc)
            }
            ExprKind::Const(literal) => {
                let value = match literal {
                    Const::Int { value, .. } => value.part_select(
                        u32::try_from(low + width - 1).ok()?,
                        u32::try_from(low).ok()?,
                    )?,
                    Const::Str(bytes) => {
                        // Drop whole bytes below the share, then take its
                        // bits from the low end of the remaining prefix.
                        let end = bytes.len().checked_sub(usize::try_from(low / 8).ok()?)?;
                        let offset = (low % 8) as u32;
                        let keep = u32::try_from(width).ok()?.checked_add(offset)?;
                        convert_string_bits(&bytes[..end], keep).part_select(keep - 1, offset)?
                    }
                    Const::Fill(bit) if low == 0 && width == 1 => Vec4::filled(1, *bit),
                    _ => return None,
                };
                Some(self.builder.add_expr(Expr {
                    kind: ExprKind::Const(Const::Int {
                        value,
                        signed: false,
                    }),
                    loc,
                }))
            }
            // A user function can return an ascending or non-zero-based
            // packed value. Keep the call as the base of every share.
            ExprKind::Call {
                callee: Callee::Function(id),
                ..
            } => {
                let result = self.function_result(*id)?;
                let design = self.design();
                let ty = design.r#type(design.object(result).ty);
                let dims = ty.packed.clone();
                self.dims_share(actual, &dims, ty.width()?, low, width, loc)
            }
            // A share of a system call or operator counts from its least significant
            // bit, so the actual is evaluated once at its own width.
            ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Conditional { .. }
            | ExprKind::Cast { .. }
            | ExprKind::Call { .. } => self.vector_share(actual, low, width, loc),
            _ => None,
        }
    }

    /// The `width` bits of an actual that is one unsigned vector, as wide
    /// as its self-determined type (IEEE 1800 §11.6.1), from `low` above its
    /// least significant bit: the actual itself when the share is the whole
    /// of it, or a select of it, so the actual is evaluated once, at its own
    /// width. `None` for an actual whose width elaboration does not read.
    fn vector_share(&mut self, actual: ExprId, low: u64, width: u64, loc: Loc) -> Option<ExprId> {
        if low == 0 && self.connection_width(actual) == Some(width) {
            return Some(actual);
        }
        let high = low.checked_add(width.checked_sub(1)?)?;
        Some(self.connection_slice(
            actual,
            i64::try_from(high).ok()?,
            i64::try_from(low).ok()?,
            loc,
        ))
    }

    /// The `width` bits from `low` of a select that is no select of a single
    /// packed vector. Compose an in-range part select with the declaration
    /// when its bounds are known. Otherwise keep the written select and use
    /// its result type, which can have fewer dimensions than the base.
    fn select_share(&mut self, actual: ExprId, low: u64, width: u64, loc: Loc) -> Option<ExprId> {
        let total = self.connection_width(actual)?;
        if low == 0 && total == width {
            return Some(actual);
        }
        let ExprKind::Select { base, ref select } = self.design().expr(actual).kind else {
            return None;
        };
        if !matches!(select, Select::Bit(_)) {
            let dims = self.value_dims(base)?;
            let bounds = dims
                .first()
                .and_then(|range| self.select_offset(*range, select));
            if let Some((offset, count)) = bounds {
                let element = total / count;
                let bits = u64::try_from(dims[0].size()).ok()?.checked_mul(element)?;
                let from = offset.checked_mul(element)?.checked_add(low)?;
                return self.dims_share(base, &dims, bits, from, width, loc);
            }
        }
        let ty = plan::elaborated_type(self.array_types.get(&actual)?)?;
        self.dims_share(actual, &ty.packed, total, low, width, loc)
    }

    /// The packed dimensions left to index in `expr`, the outermost first:
    /// those of a name, less one for each index of a select of it. Empty
    /// for any other value, whose bits are counted from zero. The indices
    /// of a chain of selects are counted without a frame per index.
    fn value_dims(&self, expr: ExprId) -> Option<Vec<Dim>> {
        let (base, indices) = self.trailing_indices(expr);
        let mut dims = match &self.design().expr(base).kind {
            ExprKind::Ref(object) => {
                let ty = self.design().r#type(self.design().object(*object).ty);
                ty.unpacked.iter().chain(&ty.packed).copied().collect()
            }
            // A part select keeps the dimensions within the one it slices;
            // only a name's own indices are composed through it.
            ExprKind::Select { .. } => return None,
            _ => Vec::new(),
        };
        dims.drain(..indices.min(dims.len()));
        Some(dims)
    }

    /// The `width` bits from `low` of `value`, which holds `total` bits in
    /// the packed dimensions `dims`: a select of its elements by their
    /// declared indices, or of the elements it reaches, one by one, when
    /// the share does not start and end between elements.
    fn dims_share(
        &mut self,
        value: ExprId,
        dims: &[Dim],
        total: u64,
        low: u64,
        width: u64,
        loc: Loc,
    ) -> Option<ExprId> {
        let end = low.checked_add(width)?;
        if width == 0 || end > total {
            return None;
        }
        if low == 0 && width == total {
            return Some(value);
        }
        let Some((range, inner)) = dims.split_first() else {
            let (left, right) = (i64::try_from(end - 1).ok()?, i64::try_from(low).ok()?);
            return Some(self.connection_slice(value, left, right, loc));
        };
        let element = total / u64::try_from(range.size()).ok().filter(|size| *size > 0)?;
        if element == 0 {
            return None;
        }
        if low.is_multiple_of(element) && width.is_multiple_of(element) {
            let left = range.index_from_right(end / element - 1)?;
            let right = range.index_from_right(low / element)?;
            return Some(self.connection_slice(value, left, right, loc));
        }
        // The elements the share reaches, the least significant first.
        let mut found = Vec::new();
        for position in low / element..=(end - 1) / element {
            let offset = position * element;
            let from = low.max(offset);
            let to = end.min(offset + element);
            let index = range.index_from_right(position)?;
            let word = self.connection_slice(value, index, index, loc);
            found.push(self.dims_share(word, inner, element, from - offset, to - from, loc)?);
        }
        self.concatenation(found, loc)
    }

    /// The `width` bits of a concatenation of `parts`, the last of them the
    /// least significant, from `low` above its least significant bit.
    fn parts_share(&mut self, parts: &[ExprId], low: u64, width: u64, loc: Loc) -> Option<ExprId> {
        let mut offset = 0u64;
        let mut found = Vec::new();
        for part in parts.iter().rev() {
            let end = offset.checked_add(self.connection_width(*part)?)?;
            let from = low.max(offset);
            let to = (low + width).min(end);
            if from < to {
                found.push(self.array_part(*part, from - offset, to - from, loc)?);
            }
            offset = end;
            if offset >= low + width {
                break;
            }
        }
        self.concatenation(found, loc)
    }

    /// The parts, the least significant first, as one concatenation.
    fn concatenation(&mut self, mut found: Vec<ExprId>, loc: Loc) -> Option<ExprId> {
        match found.as_slice() {
            [] => None,
            [one] => Some(*one),
            _ => {
                found.reverse();
                Some(self.builder.add_expr(Expr {
                    kind: ExprKind::Concat(found.into_boxed_slice()),
                    loc,
                }))
            }
        }
    }

    /// The offset from the right bound and the number of elements selected
    /// within a declared dimension. Both bounds must be known and in range.
    fn select_offset(&self, range: Dim, select: &Select) -> Option<(u64, u64)> {
        // The declared right bound is the least significant bit. Reject
        // out-of-range indices before converting them to unsigned offsets;
        // otherwise a slice could silently name unrelated bits.
        let above = |index: i128| -> Option<u64> {
            let index = i64::try_from(index).ok()?;
            range
                .range()
                .contains(&index)
                .then_some(index.abs_diff(range.right))
        };
        match select {
            Select::Bit(index) => Some((above(self.design_constant(*index)?)?, 1)),
            Select::Part { left, right } => {
                let left = above(self.design_constant(*left)?)?;
                let right = above(self.design_constant(*right)?)?;
                // A part select must run in the declaration's direction.
                Some((right, left.checked_sub(right)?.checked_add(1)?))
            }
            Select::Up { base, width } | Select::Down { base, width } => {
                let (base, width) = (self.design_constant(*base)?, self.design_constant(*width)?);
                let width = u64::try_from(width).ok().filter(|width| *width > 0)?;
                let far = if matches!(select, Select::Up { .. }) {
                    base.checked_add(i128::from(width - 1))?
                } else {
                    base.checked_sub(i128::from(width - 1))?
                };
                let (near, far) = (above(base)?, above(far)?);
                Some((near.min(far), width))
            }
        }
    }

    /// A direct reference to a single vector and its declared bit range.
    pub(super) fn vector_object(&self, base: ExprId) -> Option<(ObjectId, Dim)> {
        let ExprKind::Ref(object) = self.design().expr(base).kind else {
            return None;
        };
        Some((object, self.bit_range(object)?))
    }

    /// The range the declaration gives the bits of `object`, when each of its
    /// indices names one bit: its packed range, or the bits of an integer
    /// atom type. A scalar has no index.
    fn bit_range(&self, object: ObjectId) -> Option<Dim> {
        let ty = self.design().r#type(self.design().object(object).ty);
        if !ty.unpacked.is_empty() || ty.packed.len() > 1 {
            return None;
        }
        // A packed array of atoms may still have multiple bits per index,
        // even when it has only one explicit dimension.
        let bits = u128::from(ty.width()?);
        ty.select_range().filter(|range| range.size() == bits)
    }

    /// The `width` bits of the net or the variable `object`, written as
    /// `base`, from `low` above its least significant bit: a select of the
    /// name, as the declaration gives its indices.
    fn vector_part(
        &mut self,
        object: ObjectId,
        base: ExprId,
        low: u64,
        width: u64,
        loc: Loc,
    ) -> Option<ExprId> {
        let bits = self
            .design()
            .r#type(self.design().object(object).ty)
            .width()?;
        if low == 0 && width == bits {
            return Some(base);
        }
        if width == 0 || low.checked_add(width)? > bits {
            return None;
        }
        let range = self.bit_range(object)?;
        let left = range.index_from_right(low + width - 1)?;
        let right = range.index_from_right(low)?;
        Some(self.connection_slice(base, left, right, loc))
    }

    /// The share between two indices in the selected expression's range.
    fn connection_slice(&mut self, base: ExprId, left: i64, right: i64, loc: Loc) -> ExprId {
        let select = if left == right {
            Select::Bit(self.index_expr(right, loc))
        } else {
            Select::Part {
                left: self.index_expr(left, loc),
                right: self.index_expr(right, loc),
            }
        };
        self.builder.add_expr(Expr {
            kind: ExprKind::Select { base, select },
            loc,
        })
    }

    /// A header select or concatenation receives a packed value of the
    /// bound expression's width, even if its object has a different width.
    pub(super) fn port_shape(
        &self,
        ctx: Ctx,
        def: DefId,
        index: usize,
        port: &Port,
    ) -> Result<PortShape, &'static str> {
        if self.port_selects.contains_key(&(def, index)) {
            return self
                .design()
                .port_select(ctx.instance, index)
                .map(|select| PortShape::NonArray(self.connection_width(select)))
                .ok_or("whose selected width is unknown");
        }
        let object = self
            .design()
            .lookup(ctx.scope, port.object_name())
            .ok_or("without a declared object")?;
        let ty = self.design().r#type(self.design().object(object).ty);
        if !ty.unpacked.is_empty() {
            return match plan::data_type(ty) {
                DataType::Array(array) => Ok(PortShape::Unpacked(array)),
                _ => Err("with unpacked dimensions"),
            };
        }
        Ok(PortShape::NonArray(ty.width()))
    }

    /// Use the stored type for the dimensions and element type of a name,
    /// word or slice. A slice's type gives its length, but splitting it
    /// needs the indices of the original declaration (IEEE 1800 §7.4.5).
    fn unpacked_actual(&self, actual: ExprId, usage: ArrayUse) -> Option<UnpackedActual> {
        let (base, slice) = match &self.design().expr(actual).kind {
            ExprKind::Ref(_)
            | ExprKind::Select {
                select: Select::Bit(_),
                ..
            } => (actual, None),
            ExprKind::Select { base, select } => (*base, Some(select)),
            _ => return None,
        };
        let DataType::Array(mut ty) = self.stored_type(base)? else {
            return None;
        };
        let ArrayDimension::Fixed(declared) = *ty.dims.first()? else {
            return None;
        };
        let range = match slice {
            None => declared,
            Some(Select::Part { left, right }) => {
                Range::new(self.design_constant(*left)?, self.design_constant(*right)?)
            }
            Some(select @ (Select::Up { base, width } | Select::Down { base, width })) => {
                let span = self
                    .design_constant(*width)?
                    .checked_sub(1)
                    .filter(|span| *span >= 0)?;
                let Some(near) = self.design_constant(*base) else {
                    // A variable base gives a length but no index into the
                    // declaration. Keep the written expression for broadcast.
                    if matches!(self.design().expr(*base).kind, ExprKind::Const(_)) {
                        return None;
                    }
                    ty.dims[0] = ArrayDimension::Fixed(Range::new(0, span));
                    return Some(UnpackedActual { ty, indexed: None });
                };
                declared.indexed_slice(near, span, matches!(select, Select::Up { .. }))
            }
            Some(Select::Bit(_)) => return None,
        };
        if matches!(usage, ArrayUse::Port)
            && (declared.position(range.left).is_none()
                || declared.position(range.right).is_none()
                || (range.left != range.right && range.is_ascending() != declared.is_ascending()))
        {
            return None;
        }
        ty.dims[0] = ArrayDimension::Fixed(range);
        Some(UnpackedActual {
            ty,
            indexed: Some((base, range)),
        })
    }

    /// The unpacked dimensions `actual` keeps when it is a name, a word or
    /// a slice of an unpacked array, and `None` for a value of another type.
    /// A constant slice keeps its bounds even if reversed or out of range.
    /// Unknown bounds leave the slice unpacked, with the same inner dimensions.
    /// A call, a concatenation and a conditional can each give
    /// an array (IEEE 1800 §5.9, §10.10, §11.4.11), and none of them is
    /// judged here.
    pub(super) fn array_dims_of(&self, actual: ExprId) -> Option<String> {
        let (base, unknown_bounds) = match self.design().expr(actual).kind {
            ExprKind::Ref(_)
            | ExprKind::Clockvar(_)
            | ExprKind::Select {
                select: Select::Bit(_),
                ..
            } => (actual, false),
            ExprKind::Select { base, .. } => {
                if let Some(slice) = self.unpacked_actual(actual, ArrayUse::Terminal) {
                    let dims = slice.ty.dims;
                    return Some(dims.iter().map(ArrayDimension::to_string).collect());
                }
                (base, true)
            }
            _ => return None,
        };
        let DataType::Array(array) = self.stored_type(base)? else {
            return None;
        };
        let (outer, inner) = array.dims.split_first()?;
        let mut dims = if unknown_bounds {
            "[?:?]".to_owned()
        } else {
            outer.to_string()
        };
        dims.extend(inner.iter().map(ArrayDimension::to_string));
        Some(dims)
    }

    /// Whether `actual` is known to give no unpacked array. A string
    /// literal, a concatenation, a conditional and a call can each give one
    /// (IEEE 1800 §5.9, §10.10, §11.4.11), so none of them is judged here.
    fn gives_no_array(&self, actual: ExprId) -> bool {
        // An operand elaboration could not read is reported where it stands.
        if self
            .design()
            .walk_expr(actual)
            .any(|expr| matches!(expr.kind, ExprKind::Unsupported))
        {
            return false;
        }
        match &self.design().expr(actual).kind {
            ExprKind::Const(value) => !matches!(value, Const::Str(_)),
            ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Replicate { .. }
            | ExprKind::Cast { .. } => true,
            ExprKind::Ref(_) | ExprKind::Select { .. } => {
                let mut base = actual;
                while let ExprKind::Select { base: inner, .. } = self.design().expr(base).kind {
                    base = inner;
                }
                if let ExprKind::Ref(object) = self.design().expr(base).kind {
                    let ty = self.design().r#type(self.design().object(object).ty);
                    if ty.is_error() {
                        return false;
                    }
                    if ty.unpacked.is_empty() {
                        return true;
                    }
                }
                self.stored_type(actual)
                    .is_some_and(|ty| !matches!(ty, DataType::Array(_)))
            }
            _ => false,
        }
    }

    fn no_array_for_port(&mut self, port: &Port, actual: ExprId, loc: Loc) {
        let text = self.design().expr_text(actual);
        let port = port_description(port);
        self.error(
            Code::Connection,
            loc,
            format!(
                "{port} is an unpacked array and takes an array, and `{text}` is none \
                 (IEEE 1800 §7.6, §23.3.3)"
            ),
        );
    }

    /// Match the dimensions before the port against the instance array, if
    /// there is one (IEEE 1800 §23.3.3.5), then check the type the port
    /// receives.
    fn unpacked_share(
        &mut self,
        port: &Port,
        formal: PortShape,
        actual: ExprId,
        supplied: UnpackedActual,
        element: Option<ArrayElement>,
        loc: Loc,
    ) -> Share {
        let dims = &supplied.ty.dims;
        let taken = match &formal {
            PortShape::NonArray(_) => &[][..],
            PortShape::Unpacked(array) => array.dims.as_slice(),
        };
        // The dimensions before the port's are those of the instance array,
        // each of the same length (IEEE 1800 §23.3.3.5).
        let split = element.as_ref().filter(|element| {
            dims.len() == taken.len() + element.spans.len()
                && dims.iter().zip(element.spans.iter()).all(|(dim, &span)| {
                    matches!(dim, ArrayDimension::Fixed(range)
                        if range.checked_len() == Some(span as u128))
                })
        });
        let dims_of_actual = dims.clone();
        // A single instance takes the whole actual. A dimension that is not
        // fixed has no size to compare before the design runs.
        if element.is_none()
            && dims
                .iter()
                .chain(taken)
                .any(|dim| !matches!(dim, ArrayDimension::Fixed(_)))
        {
            return Share::Whole;
        }
        let inner = &dims[split.map_or(0, |element| element.spans.len())..];
        if inner.len() != taken.len() || !inner.iter().zip(taken).all(|(a, b)| a.equivalent(b)) {
            let shape: String = dims.iter().map(ArrayDimension::to_string).collect();
            let taken = if taken.is_empty() {
                "no unpacked dimension".to_owned()
            } else {
                let dims: String = taken.iter().map(ArrayDimension::to_string).collect();
                format!("the unpacked dimensions `{dims}`")
            };
            let text = self.design().expr_text(actual);
            let port = port_description(port);
            let message = match &element {
                Some(element) => {
                    let before = match &*element.spans {
                        [span] => format!("a dimension of {span} elements"),
                        spans => {
                            let spans: Vec<String> = spans.iter().map(usize::to_string).collect();
                            format!("dimensions of {} elements", spans.join(" by "))
                        }
                    };
                    format!(
                        "{port} of an instance array of {} elements takes an actual with {taken}, \
                         to each element, or with {before} before that, split between them, and \
                         `{text}` has `{shape}` (IEEE 1800 §23.3.3.5)",
                        element.count,
                    )
                }
                None => format!(
                    "{port} takes an actual with {taken}, and `{text}` has `{shape}` \
                     (IEEE 1800 §23.3.3.5)"
                ),
            };
            self.error(Code::Connection, loc, message);
            return Share::Unconnected;
        }
        // A single packed port can convert the width of its element. An
        // array assignment requires equivalent element types (§6.22, §7.6).
        if let PortShape::Unpacked(array) = formal {
            let target = DataType::Array(array);
            let mut received = DataType::Array(supplied.ty);
            for _ in 0..split.map_or(0, |element| element.spans.len()) {
                if let DataType::Array(array) = received {
                    received = array.element_type();
                }
            }
            if !target.accepts_aggregate_assignment(&received) {
                let text = self.design().expr_text(actual);
                let port = port_description(port);
                self.error(
                    Code::Connection,
                    loc,
                    format!(
                        "{port} requires an array of type `{target}`, but `{text}` supplies \
                         `{received}` with an incompatible element type (IEEE 1800 §7.6)"
                    ),
                );
                return Share::Unconnected;
            }
        }
        let Some(element) = split else {
            return Share::Whole;
        };
        let Some((base, range)) = supplied.indexed else {
            let text = self.design().expr_text(actual);
            self.unsupported(
                Section::InstanceArrays,
                loc,
                &format!("splitting the unpacked slice `{text}` with a variable base across an instance array"),
            );
            return Share::Unconnected;
        };
        // The outer dimension is indexed in the range of the actual, which
        // can be a slice of the declaration; those inside it are whole.
        let mut part = base;
        for (dimension, place) in element.places().into_iter().enumerate() {
            let range = match dimension {
                0 => Some(range),
                _ => match dims_of_actual[dimension] {
                    ArrayDimension::Fixed(range) => Some(range),
                    _ => None,
                },
            };
            let Some(at) = range
                .and_then(|range| range.index_at(place))
                .and_then(|at| i64::try_from(at).ok())
            else {
                return self.unread(actual, loc);
            };
            part = self.connection_slice(part, at, at, loc);
        }
        Share::Part(part)
    }

    /// Checks the actual of each port where it or the port is an unpacked
    /// array, and gives each element of an instance array its share, once
    /// the port's select or concatenation is bound and before a `ref` port
    /// reads its connection.
    pub(super) fn split_array_ports(&mut self, ctx: Ctx, def: DefId, ports: &[Port]) {
        let scope = &self.hierarchy.scopes[ctx.plan_scope];
        let element = scope.element.clone();
        let systemverilog = scope
            .node
            .as_ref()
            .is_some_and(|node| node.language().is_systemverilog());
        for (index, port) in ports.iter().enumerate() {
            let Some(connection) = self.design().instance(ctx.instance).connections.get(index)
            else {
                continue;
            };
            let Some(actual) = connection.expr else {
                continue;
            };
            let loc = connection.loc;
            // A `ref` port of a single instance compares the types itself.
            if element.is_none() && port.direction == Some(super::Direction::Ref) {
                continue;
            }
            let unpacked = self.unpacked_actual(actual, ArrayUse::Port);
            if !systemverilog && unpacked.is_some() {
                let text = self.design().expr_text(actual);
                self.error(
                    Code::Connection,
                    loc,
                    format!("array `{text}` needs an array index here (IEEE 1364-2005 §3.10)"),
                );
                self.builder.set_connection(ctx.instance, index, None);
                continue;
            }
            // A port that binds nothing, `.E()`, has no width to hold its
            // actual to: each element keeps the actual whole.
            if let Some(PortExpression::Empty) = self.port_selects.get(&(def, index)) {
                continue;
            }
            let formal = self.port_shape(ctx, def, index, port);
            let Some(element) = &element else {
                let share = match (formal, unpacked) {
                    (Ok(formal), Some(supplied)) => {
                        self.unpacked_share(port, formal, actual, supplied, None, loc)
                    }
                    (Ok(PortShape::Unpacked(_)), None) if self.gives_no_array(actual) => {
                        self.no_array_for_port(port, actual, loc);
                        Share::Unconnected
                    }
                    _ => Share::Whole,
                };
                if matches!(share, Share::Unconnected) {
                    self.builder.set_connection(ctx.instance, index, None);
                }
                continue;
            };
            let share = match (formal, unpacked) {
                (Ok(formal), Some(supplied)) => {
                    self.unpacked_share(port, formal, actual, supplied, Some(element.clone()), loc)
                }
                (Ok(PortShape::Unpacked(_)), None) if self.gives_no_array(actual) => {
                    self.no_array_for_port(port, actual, loc);
                    Share::Unconnected
                }
                (Ok(PortShape::NonArray(Some(width))), None) => {
                    let share = self.array_share(actual, width, element, loc);
                    // A destination was checked where it was written: the
                    // width of one in error says nothing more.
                    let refused = port.direction.is_some_and(super::Direction::is_driven)
                        && self.reported_in_apart_from_selects(self.design().expr(actual).loc);
                    if let (Share::Mismatch(found), false) = (&share, refused) {
                        let text = self.design().expr_text(actual);
                        let port = port_description(port);
                        self.error(
                            Code::Connection,
                            loc,
                            format!(
                                "{port} of an instance array of {} elements takes `{width}` bits, to each element, or `{}` bits, split between them, and `{text}` has {found}",
                                element.count,
                                whole(width, element),
                            ),
                        );
                    }
                    share
                }
                (formal, _) => {
                    let reason = match formal {
                        Err(reason) => reason,
                        Ok(PortShape::NonArray(_)) => "without a packed integral width",
                        Ok(PortShape::Unpacked(_)) => "with unpacked dimensions",
                    };
                    let what = format!(
                        "binding an instance-array actual to {} {reason}",
                        port_description(port)
                    );
                    self.unsupported(Section::InstanceArrays, loc, &what);
                    Share::Unconnected
                }
            };
            match share {
                Share::Whole => {}
                Share::Part(part) => self.builder.set_connection(ctx.instance, index, Some(part)),
                Share::Unconnected | Share::Mismatch(_) => {
                    self.builder.set_connection(ctx.instance, index, None);
                }
            }
        }
    }
}

fn port_description(port: &Port) -> String {
    if port.name.is_empty() {
        "a port".to_owned()
    } else {
        format!("the port `{}`", port.name)
    }
}
