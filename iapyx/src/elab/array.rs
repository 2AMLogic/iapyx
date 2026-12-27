//! The ports and the terminals of an instance array (IEEE 1364-2005 clause
//! 7, §12.1; IEEE 1800 §23.3.3, §28.3.6). An actual is as wide as the port,
//! and every element takes it whole, or as wide as the port times the
//! elements, and each takes its share: the element of the left bound as
//! written takes the most significant bits. An actual of another width is
//! an error.

use iapyx_syntax::{ast, SyntaxKind::SELECT, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use super::plan::{self, ArrayElement};
use super::{Ctx, DefId, Elaborator};
use crate::design::{
    Callee, Code, Const, Dim, Element, Expr, ExprId, ExprKind, Loc, ObjKind, ObjectId, Port,
    Section, Select, SubroutineKind,
};
use crate::typing::value::convert_string_bits;

/// What an element of an instance array connects to a port of `width` bits.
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
pub(super) fn whole(width: u64, element: ArrayElement) -> u64 {
    width.saturating_mul(element.count as u64)
}

impl Elaborator<'_> {
    /// The share of `actual` the `element` of an instance array takes for a
    /// port of `width` bits.
    pub(super) fn array_share(
        &mut self,
        actual: ExprId,
        width: u64,
        element: ArrayElement,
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

    /// A connection reads parameters and specparams in its enclosing plan
    /// scope. Use the lowered types for nets and variables, including implicit nets.
    pub(super) fn with_array_operand_site<T>(
        &self,
        ctx: Ctx,
        read: impl FnOnce(plan::Site<'_>) -> T,
    ) -> T {
        read(plan::Site {
            reference: None,
            in_specparam: true,
            declaration: &|name| {
                let design = self.design();
                let object = design.object(self.lookup(ctx, name)?);
                match object.kind {
                    ObjKind::Param { .. } | ObjKind::Specparam { .. } => None,
                    _ => Some(plan::Declaration::LoweredVariable(plan::data_type(
                        design.r#type(object.ty),
                    ))),
                }
            },
        })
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
                let ty = self.with_array_operand_site(ctx, |site| {
                    plan::expression_type_resolved(
                        self.hierarchy,
                        ctx.plan_scope,
                        &operand,
                        site,
                        plan::Lowered::default(),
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
        true
    }

    /// A driven bit or indexed part select must identify its destination
    /// before the connection is distributed. Follow the written objects
    /// through selects and concatenations.
    pub(super) fn unresolved_destination_select(&self, expr: ExprId) -> Option<ExprId> {
        match &self.design().expr(expr).kind {
            ExprKind::Select {
                select:
                    Select::Bit(index)
                    | Select::Up { base: index, .. }
                    | Select::Down { base: index, .. },
                ..
            } if self.design_constant(*index).is_none() => Some(expr),
            ExprKind::Select { base, .. } => self.unresolved_destination_select(*base),
            ExprKind::Concat(parts) => parts
                .iter()
                .find_map(|part| self.unresolved_destination_select(*part)),
            _ => None,
        }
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
            let ty = design.r#type(design.object(object).ty);
            if ty.unpacked.is_empty()
                && ty.packed.is_empty()
                && matches!(ty.element, Element::Logic | Element::Bit)
            {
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
            } => matches!(
                self.design().subroutine(*id).kind,
                SubroutineKind::Task | SubroutineKind::Function { returns: None }
            ),
            _ => false,
        }
    }

    fn unread(&mut self, actual: ExprId, loc: Loc) -> Share {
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
                // A select of a single packed vector has one bit at each
                // index of the declaration. A select of anything else, a
                // word of an unpacked array or a slice of a multidimensional
                // packed value, is one unsigned vector as wide as its type,
                // which the typing layer read as the actual was lowered, as
                // an operator expression is.
                let ExprKind::Ref(object) = design.expr(*base).kind else {
                    return self.array_widths.get(&expr).copied();
                };
                if self.bit_range(object).is_none() {
                    return self.array_widths.get(&expr).copied();
                }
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
                    _ => self.select_offset(object, select).map(|(_, width)| width),
                }
            }
            ExprKind::Concat(parts) => self.parts_width(parts),
            ExprKind::Replicate { count, parts } => {
                let count = u64::try_from(self.design_constant(*count)?).ok()?;
                count.checked_mul(self.parts_width(parts)?)
            }
            // An operator expression, a call, or a select of a name that is
            // no select of a single packed vector, is one unsigned vector as
            // wide as its self-determined type (IEEE 1800 §11.6.1), which the
            // typing layer read as the actual was lowered.
            ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Conditional { .. }
            | ExprKind::Call { .. } => self.array_widths.get(&expr).copied(),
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
            _ => self.array_constants.get(&expr).copied(),
        }
    }

    /// The `width` bits of `actual` from `low` above its least significant
    /// bit, as Verilog writes them; `None` for an actual whose bits
    /// elaboration does not read.
    fn array_part(&mut self, actual: ExprId, low: u64, width: u64, loc: Loc) -> Option<ExprId> {
        match &self.design().expr(actual).kind {
            ExprKind::Ref(object) => self.vector_part(*object, actual, low, width, loc),
            ExprKind::Select { base, select } => {
                let base = *base;
                // A select of a name with a single bit range names bits of
                // the declaration. A select of anything else, a word of an
                // unpacked array, a packed select of such a word or a slice
                // of a multidimensional packed value, is one unsigned
                // vector, as an operator expression is.
                let object = match self.design().expr(base).kind {
                    ExprKind::Ref(object) => object,
                    _ => return self.vector_share(actual, low, width, loc),
                };
                if self.bit_range(object).is_none() {
                    return self.vector_share(actual, low, width, loc);
                }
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
                    let high = low.checked_add(width.checked_sub(1)?)?;
                    return Some(self.connection_slice(
                        actual,
                        i64::try_from(high).ok()?,
                        i64::try_from(low).ok()?,
                        loc,
                    ));
                }
                let (select_low, select_width) = self.select_offset(object, select)?;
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
            // An operator expression, a call, or a select that is one
            // unsigned vector as wide as its self-determined type, is
            // zero-based and descending, as an indexed part select is: its
            // share is a select of it, from its least significant bit, so
            // the actual is evaluated once, at its own width.
            ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Conditional { .. }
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

    /// Where a select of `object` starts, in bits above the object's least
    /// significant bit, and how many it takes; `None` for a select whose
    /// operands are not known integers, whose bounds are outside the
    /// declaration or in the wrong direction, or whose object is not a
    /// single packed bit vector.
    fn select_offset(&self, object: ObjectId, select: &Select) -> Option<(u64, u64)> {
        let range = self.bit_range(object)?;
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
        // Step from the declared right bound towards the left, preserving
        // the declaration's direction even for a multi-bit share.
        let index = |above: u64| -> Option<i64> {
            let right = i128::from(range.right);
            let above = i128::from(above);
            i64::try_from(if range.is_ascending() {
                right - above
            } else {
                right + above
            })
            .ok()
        };
        Some(self.connection_slice(base, index(low + width - 1)?, index(low)?, loc))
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

    /// The bits the port of an instance takes in the scope `ctx` declares:
    /// those of its object, or of the select or the concatenation its header
    /// binds, or the reason its width cannot be used for array binding.
    fn port_width(
        &self,
        ctx: Ctx,
        def: DefId,
        index: usize,
        port: &Port,
    ) -> Result<u64, &'static str> {
        if self.port_selects.contains_key(&(def, index)) {
            return self
                .design()
                .port_select(ctx.instance, index)
                .and_then(|select| self.connection_width(select))
                .ok_or("whose selected width is unknown");
        }
        let object = self
            .design()
            .lookup(ctx.scope, port.object_name())
            .ok_or("without a declared object")?;
        let ty = self.design().r#type(self.design().object(object).ty);
        if !ty.unpacked.is_empty() {
            return Err("with unpacked dimensions");
        }
        ty.width().ok_or("without a packed integral width")
    }

    /// Gives each element of an instance array its share of the actual of
    /// each of its ports, once the port's select or concatenation is bound
    /// and before a `ref` port reads its connection.
    pub(super) fn split_array_ports(&mut self, ctx: Ctx, def: DefId, ports: &[Port]) {
        let Some(element) = self.hierarchy.scopes[ctx.plan_scope].element else {
            return;
        };
        for (index, port) in ports.iter().enumerate() {
            let Some(connection) = self.design().instance(ctx.instance).connections.get(index)
            else {
                continue;
            };
            let Some(actual) = connection.expr else {
                continue;
            };
            let loc = connection.loc;
            let width = match self.port_width(ctx, def, index, port) {
                Ok(width) => width,
                Err(reason) => {
                    self.builder.set_connection(ctx.instance, index, None);
                    let what = format!(
                        "binding an instance-array actual to {} {reason}",
                        port_description(port)
                    );
                    self.unsupported(Section::InstanceArrays, loc, &what);
                    continue;
                }
            };
            match self.array_share(actual, width, element, loc) {
                Share::Whole => {}
                Share::Part(part) => self.builder.set_connection(ctx.instance, index, Some(part)),
                Share::Unconnected => self.builder.set_connection(ctx.instance, index, None),
                Share::Mismatch(found) => {
                    self.builder.set_connection(ctx.instance, index, None);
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
