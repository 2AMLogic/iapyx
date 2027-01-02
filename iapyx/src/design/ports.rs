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
    pub(crate) fn port_parts(
        &self,
        instance: InstanceId,
        slot: usize,
    ) -> impl Iterator<Item = (ObjectId, PortSelect)> + '_ {
        let mut parts = &[][..];
        let single = match self.port_binding(instance, slot) {
            Some(PortBinding::Whole(object)) => Some((object, PortSelect::Whole)),
            Some(PortBinding::Expression(expr)) => match &self.expr(expr).kind {
                ExprKind::Concat(members) => {
                    parts = members.as_ref();
                    None
                }
                _ => self.port_reference(expr),
            },
            None => None,
        };
        single
            .into_iter()
            .chain(parts.iter().filter_map(|&part| self.port_reference(part)))
    }

    /// Whether ports of the requested directions cover every index of a
    /// terminal. Check the union of ranges, without enumerating vector bits.
    pub(crate) fn port_covers(
        &self,
        object: ObjectId,
        select: Option<Dim>,
        accepts: impl Fn(Direction) -> bool,
    ) -> bool {
        let declared = self.object(object);
        if declared.port.is_none() {
            return false;
        }
        let instance = self.scope(declared.scope).instance;
        let ports = &self.def(self.instance(instance).def).ports;
        let key = identifier_key(&declared.name);
        let mut spans = Vec::new();
        for (slot, port) in ports.iter().enumerate() {
            if !port.direction.is_some_and(&accepts)
                || !port.objects().any(|name| identifier_key(name) == key)
            {
                continue;
            }
            for (id, selected) in self.port_parts(instance, slot) {
                if id == object {
                    let Some(range) = selected.bounds() else {
                        return true;
                    };
                    spans.push(range.range().into_inner());
                }
            }
        }
        let Some(wanted) = select.or_else(|| self.r#type(declared.ty).select_range()) else {
            return false;
        };
        let (mut next, last) = wanted.range().into_inner();
        spans.sort_unstable();
        for (low, high) in spans {
            if low > next {
                break;
            }
            if high >= last {
                return true;
            }
            next = next.max(high + 1);
        }
        false
    }
}
