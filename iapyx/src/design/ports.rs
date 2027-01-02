//! Port bindings as seen by specify terminals and SDF entries. A slot
//! names a whole object, a selected range or a concatenation in the
//! instance. Several slots can name different parts of the same object.

use super::{
    identifier_key, Design, Dim, Direction, ExprId, ExprKind, InstanceId, ObjKind, ObjectId, Select,
};

pub(crate) enum PortBinding {
    Whole(ObjectId),
    Expression(ExprId),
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
    pub(crate) fn port_reference(&self, expr: ExprId) -> Option<(ObjectId, Option<Dim>)> {
        let (base, select) = match &self.expr(expr).kind {
            ExprKind::Ref(id) => return Some((*id, None)),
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
        let range = match select {
            Select::Bit(bit) => {
                let bit = index(*bit)?;
                Dim::new(bit, bit)
            }
            Select::Part { left, right } => Dim::new(index(*left)?, index(*right)?),
            Select::Up { base, width } | Select::Down { base, width } => {
                let base = index(*base)?;
                let span = index(*width)?.checked_sub(1).filter(|span| *span >= 0)?;
                let other = if matches!(select, Select::Up { .. }) {
                    base.checked_add(span)?
                } else {
                    base.checked_sub(span)?
                };
                Dim::new(base, other)
            }
        };
        Some((object, Some(range)))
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
            match self.port_binding(instance, slot) {
                Some(PortBinding::Whole(id)) if object == id => return true,
                Some(PortBinding::Expression(expr)) => {
                    let parts = match &self.expr(expr).kind {
                        ExprKind::Concat(parts) => parts.as_ref(),
                        _ => std::slice::from_ref(&expr),
                    };
                    for &part in parts {
                        let Some((id, range)) = self.port_reference(part) else {
                            continue;
                        };
                        if id != object {
                            continue;
                        }
                        let Some(range) = range else { return true };
                        spans.push(range.range().into_inner());
                    }
                }
                _ => {}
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
