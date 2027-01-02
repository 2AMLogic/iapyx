//! Port bindings as seen by drivers, specify terminals and SDF entries. A slot
//! names a whole object, a selected range or a concatenation in the
//! instance. Several slots can name different parts of the same object.

use super::{
    identifier_key, Design, Dim, Direction, ExprId, ExprKind, InstanceId, ObjKind, ObjectId, Select,
};

pub(crate) enum PortBinding {
    Whole(ObjectId),
    Expression(ExprId),
}

/// Indexing removes a packed dimension. A slice preserves it even when
/// it contains just one row (IEEE 1800 §7.4.6).
#[derive(Clone, Copy)]
pub(crate) enum PortSelect {
    Whole,
    Bit(i64),
    Part(Dim),
}

impl PortSelect {
    pub(crate) fn bounds(self) -> Option<Dim> {
        match self {
            Self::Whole => None,
            Self::Bit(bit) => Some(Dim::new(bit, bit)),
            Self::Part(range) => Some(range),
        }
    }
}

impl Design {
    /// The local binding of one header slot, independent of whether the
    /// parent supplies an actual. An empty or rejected slot binds nothing.
    pub(crate) fn port_binding(&self, instance: InstanceId, slot: usize) -> Option<PortBinding> {
        if let Some(expr) = self.port_selects.get(&(instance, slot as u32)) {
            return expr.map(PortBinding::Expression);
        }
        let instance = self.instance(instance);
        let name = self.def(instance.def).ports.get(slot)?.object_name();
        let object = self.lookup(instance.scope?, name)?;
        self.object(object).port.map(|_| PortBinding::Whole(object))
    }

    /// A single reference in a port expression or connection. The bounds
    /// are declared indices, before conversion to offsets in a packed value.
    pub(crate) fn port_reference(&self, expr: ExprId) -> Option<(ObjectId, PortSelect)> {
        let (base, select) = match &self.expr(expr).kind {
            ExprKind::Ref(id) => return Some((*id, PortSelect::Whole)),
            ExprKind::Select { base, select } => (*base, select),
            _ => return None,
        };
        let ExprKind::Ref(object) = self.expr(base).kind else {
            return None;
        };
        let index = |expr: ExprId| {
            if let Some(&index) = self.specify.select_constants.get(&expr) {
                return Some(index);
            }
            let value = match &self.expr(expr).kind {
                ExprKind::Const(value) => value,
                ExprKind::Ref(id) => match &self.object(*id).kind {
                    ObjKind::Param {
                        value: Some(value), ..
                    } => value,
                    _ => return None,
                },
                _ => return None,
            };
            i64::try_from(value.to_i128()?).ok()
        };
        let selected = match select {
            Select::Bit(bit) => PortSelect::Bit(index(*bit)?),
            Select::Part { left, right } => {
                PortSelect::Part(Dim::new(index(*left)?, index(*right)?))
            }
            Select::Up { base, width } | Select::Down { base, width } => {
                let base = index(*base)?;
                let span = index(*width)?.checked_sub(1).filter(|span| *span >= 0)?;
                let other = if matches!(select, Select::Up { .. }) {
                    base.checked_add(span)?
                } else {
                    base.checked_sub(span)?
                };
                PortSelect::Part(Dim::new(base, other))
            }
        };
        Some((object, selected))
    }

    /// Each whole object or selected range bound by the slot, including
    /// repeated references within a concatenation, in written order.
    /// Keep a missing binding distinct from a range that covers no
    /// part of a particular terminal.
    pub(crate) fn port_parts(
        &self,
        instance: InstanceId,
        slot: usize,
    ) -> Option<impl Iterator<Item = (ObjectId, PortSelect)> + '_> {
        let mut parts = &[][..];
        let single = match self.port_binding(instance, slot)? {
            PortBinding::Whole(object) => Some((object, PortSelect::Whole)),
            PortBinding::Expression(expr) => match &self.expr(expr).kind {
                ExprKind::Concat(members) => {
                    parts = members.as_ref();
                    None
                }
                _ => self.port_reference(expr),
            },
        };
        Some(
            single
                .into_iter()
                .chain(parts.iter().filter_map(|&part| self.port_reference(part))),
        )
    }

    /// Collect the bindings once for all directions a terminal may need.
    /// A failed slot has no usable range, even if its object was declared.
    pub(crate) fn port_coverage(&self, object: ObjectId, select: Option<Dim>) -> PortCoverage {
        let declared = self.object(object);
        let instance = self.scope(declared.scope).instance;
        let ports = &self.def(self.instance(instance).def).ports;
        let key = identifier_key(&declared.name);
        let wanted = select
            .or_else(|| self.r#type(declared.ty).select_range())
            .map_or((0, 0), |range| range.range().into_inner());
        let mut coverage = PortCoverage {
            wanted,
            spans: Vec::new(),
            failed: false,
        };
        if self.instance(instance).scope != Some(declared.scope) {
            return coverage;
        }
        for (slot, port) in ports.iter().enumerate() {
            if !port.objects().any(|name| identifier_key(name) == key) {
                continue;
            }
            // In particular, a mixed-direction concatenation has no
            // direction for the slot as a whole (§23.2.2.1, example 7).
            let Some((direction, parts)) = port.direction.zip(self.port_parts(instance, slot))
            else {
                coverage.failed = true;
                continue;
            };
            for (id, selected) in parts {
                if id == object {
                    let span = selected
                        .bounds()
                        .map_or(wanted, |range| range.range().into_inner());
                    coverage.spans.push((span, direction));
                }
            }
        }
        coverage.spans.sort_unstable_by_key(|&(span, _)| span);
        coverage
    }
}

pub(crate) struct PortCoverage {
    wanted: (i64, i64),
    spans: Vec<((i64, i64), Direction)>,
    /// A slot naming this object failed to bind in this instance.
    pub(crate) failed: bool,
}

impl PortCoverage {
    /// Do successfully bound ports of these directions cover every index?
    /// Walk the union of their ranges without enumerating vector bits.
    pub(crate) fn covers(&self, accepts: impl Fn(Direction) -> bool) -> bool {
        let (mut next, last) = self.wanted;
        for &((low, high), direction) in &self.spans {
            if low > next {
                break;
            }
            if !accepts(direction) {
                continue;
            }
            if high >= last {
                return true;
            }
            next = next.max(high + 1);
        }
        false
    }
}
