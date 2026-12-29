//! The elements, slices, bits and part selects of nets and variables
//! (IEEE 1800-2017 §38.19 to §38.21 and clauses 11.5 and 37). The rules are
//! in `docs/vpi.md`, under "Object lookup".

use super::{net_type, variable_type, Handle, Lookup, ObjectType, Unavailable};
use crate::design::{Dim, Element, ObjKind, ObjectId, Type};

/// The dimensions of a net or a variable, one index each.
struct Shape<'d> {
    ty: &'d Type,
    is_net: bool,
    /// The unpacked dimensions, the packed ones and, for an element of more
    /// than one bit, the `[n-1:0]` of its bits (IEEE 1800-2017 §7.4.1).
    dims: Vec<Dim>,
}

/// A [`Handle::Select`] or a [`Handle::Part`] read against its design.
struct Selection<'d> {
    shape: Shape<'d>,
    object: ObjectId,
    depth: usize,
    offset: u64,
    part: Option<Dim>,
}

impl Selection<'_> {
    fn unpacked(&self) -> usize {
        self.shape.ty.unpacked.len()
    }

    fn is_array(&self) -> bool {
        self.depth < self.unpacked()
    }

    /// Whether every index is consumed and the last one took a bit.
    fn is_bit(&self) -> bool {
        self.depth > self.unpacked() && self.depth == self.shape.dims.len()
    }
}

/// One `[...]` after a name.
enum Select {
    Index(i64),
    Part(i64, i64),
}

impl<'d> Lookup<'d> {
    /// `vpi_handle_by_index`: one index of the leftmost dimension `handle`
    /// has left, the unpacked dimensions before the packed ones. `None` for
    /// an index out of bounds, and for what has no dimension left or is no
    /// net or variable.
    pub fn index(&self, handle: Handle, index: i64) -> Option<Handle> {
        let (object, depth, offset) = position(handle)?;
        let shape = self.shape(object)?;
        let dim = *shape.dims.get(depth)?;
        if !dim.range().contains(&index) {
            return None;
        }
        let offset = offset
            .checked_mul(u64::try_from(dim.size()).ok()?)?
            .checked_add(index.abs_diff(*dim.range().start()))?;
        Some(Handle::Select {
            object,
            depth: u32::try_from(depth + 1).ok()?,
            offset,
            array: depth + 1 < shape.ty.unpacked.len(),
        })
    }

    /// `vpi_handle_by_multi_index`: the indices one after another, leftmost
    /// first. `None` for an empty list.
    pub fn multi_index(&self, handle: Handle, indices: &[i64]) -> Option<Handle> {
        let (&first, rest) = indices.split_first()?;
        rest.iter()
            .try_fold(self.index(handle, first)?, |found, &index| {
                self.index(found, index)
            })
    }

    /// `vpiParent` of a selection. For an element or a slice of an array it
    /// is the object; for a slice or a bit of a packed value, that whole
    /// value (IEEE 1800-2017 §37.17 detail 26); for a part select, what it
    /// selects from (§37.59 detail 10). `None` for anything else.
    pub fn parent(&self, handle: Handle) -> Option<Handle> {
        let selection = self.selection(handle)?;
        let depth = match selection.part {
            Some(_) => selection.depth,
            None if selection.depth > selection.unpacked() => selection.unpacked(),
            None => 0,
        };
        if depth == 0 {
            return Some(Handle::Object(selection.object));
        }
        let consumed = selection.shape.dims.get(depth..selection.depth)?;
        let below = consumed.iter().try_fold(1u64, |count, dim| {
            count.checked_mul(u64::try_from(dim.size()).ok()?)
        })?;
        Some(Handle::Select {
            object: selection.object,
            depth: u32::try_from(depth).ok()?,
            offset: selection.offset / below,
            array: depth < selection.unpacked(),
        })
    }

    /// The part select `[left:right]` of what `handle` is. The unpacked
    /// dimensions must be consumed, both bounds be in the dimension and they
    /// run in its direction (IEEE 1800-2017 §11.5.1).
    fn part(&self, handle: Handle, left: i64, right: i64) -> Option<Handle> {
        let (object, depth, offset) = position(handle)?;
        let shape = self.shape(object)?;
        let dim = *shape.dims.get(depth)?;
        let inside = dim.range().contains(&left) && dim.range().contains(&right);
        let directed = left == right || (left < right) == dim.is_ascending();
        if depth < shape.ty.unpacked.len() || !inside || !directed {
            return None;
        }
        Some(Handle::Part {
            object,
            depth: u32::try_from(depth).ok()?,
            offset,
            left,
            right,
        })
    }

    /// Finds a name that ends in indices or a part select.
    pub(super) fn find_selected(&self, reference: Option<Handle>, name: &str) -> Option<Handle> {
        let (base, selects) = split_selects(name)?;
        selects
            .into_iter()
            .try_fold(
                self.find_declared(reference, base)?,
                |found, select| match select {
                    Select::Index(index) => self.index(found, index),
                    Select::Part(left, right) => self.part(found, left, right),
                },
            )
    }

    /// The shape of a net or a variable; `None` for any other object.
    fn shape(&self, object: ObjectId) -> Option<Shape<'d>> {
        let is_net = match self.design.object(object).kind {
            ObjKind::Net(_) => true,
            ObjKind::Var => false,
            _ => return None,
        };
        let ty = self.data_type(object).ok()?;
        if ty.element == Element::Event {
            return None;
        }
        let mut dims: Vec<Dim> = ty.unpacked.iter().chain(&ty.packed).copied().collect();
        if let Some(bits @ 2..) = ty.element.bits() {
            dims.push(Dim::new(i64::from(bits) - 1, 0));
        }
        Some(Shape { ty, is_net, dims })
    }

    /// Reads a selection, `None` for another handle and for one that is not
    /// of this design.
    fn selection(&self, handle: Handle) -> Option<Selection<'d>> {
        let (object, depth, offset, part) = match handle {
            Handle::Select {
                object,
                depth,
                offset,
                ..
            } => (object, depth, offset, None),
            Handle::Part {
                object,
                depth,
                offset,
                left,
                right,
            } => (object, depth, offset, Some(Dim::new(left, right))),
            _ => return None,
        };
        let shape = self.shape(object)?;
        let depth = usize::try_from(depth).ok()?;
        (depth <= shape.dims.len()).then_some(Selection {
            shape,
            object,
            depth,
            offset,
            part,
        })
    }

    fn read(&self, handle: Handle) -> Result<Selection<'d>, Unavailable> {
        self.selection(handle).ok_or(Unavailable::Unsupported)
    }

    pub(super) fn selection_type(&self, handle: Handle) -> Result<ObjectType, Unavailable> {
        let selection = self.read(handle)?;
        let Shape { ty, is_net, .. } = selection.shape;
        if selection.part.is_some() {
            return Ok(ObjectType::PartSelect);
        }
        if selection.is_bit() {
            return Ok(if is_net {
                ObjectType::NetBit
            } else {
                ObjectType::RegBit
            });
        }
        let scalar = if is_net {
            net_type(ty.element)
        } else {
            variable_type(ty.element)
        };
        let array = if is_net {
            ObjectType::NetArray
        } else {
            ObjectType::RegArray
        };
        scalar
            .map(|scalar| if selection.is_array() { array } else { scalar })
            .ok_or(Unavailable::Unsupported)
    }

    /// The elements of what remains of an array, else the bits.
    pub(super) fn selection_size(&self, handle: Handle) -> Result<u64, Unavailable> {
        let selection = self.read(handle)?;
        let element = selection.shape.ty.element;
        let remaining = if selection.is_array() {
            &selection.shape.dims[selection.depth..selection.unpacked()]
        } else if element == Element::String {
            return Err(Unavailable::Unsupported);
        } else if element.bits().is_none() {
            return Err(Unavailable::Inapplicable);
        } else {
            &selection.shape.dims[selection.depth..]
        };
        // A part select takes the place of the first dimension that remains.
        let (first, rest) = match selection.part {
            Some(part) => (part.size(), remaining.get(1..).unwrap_or_default()),
            None => (1, remaining),
        };
        rest.iter()
            .try_fold(first, |size, dim| size.checked_mul(dim.size()))
            .and_then(|size| u64::try_from(size).ok())
            .ok_or(Unavailable::Unsupported)
    }

    pub(super) fn selection_is_vector(&self, handle: Handle) -> Result<bool, Unavailable> {
        let selection = self.read(handle)?;
        Ok(if selection.part.is_some() {
            true
        } else if selection.depth <= selection.unpacked() {
            selection.shape.ty.select_range().is_some()
        } else {
            !selection.is_bit()
        })
    }

    /// An element keeps the signedness of the declaration; a select of a
    /// packed value is unsigned (IEEE 1800-2017 §7.4.1 and §11.8.1).
    pub(super) fn selection_is_signed(&self, handle: Handle) -> Result<bool, Unavailable> {
        let selection = self.read(handle)?;
        Ok(selection.part.is_none()
            && selection.depth <= selection.unpacked()
            && selection.shape.ty.signed)
    }

    pub(super) fn selection_bounds(&self, handle: Handle) -> Result<Dim, Unavailable> {
        let selection = self.read(handle)?;
        selection
            .part
            .or_else(|| selection.shape.dims.get(selection.depth).copied())
            .ok_or(Unavailable::Inapplicable)
    }

    /// The dimensions `vpiRange` iterates for a selection, numbered as in
    /// [`Handle::Range`]: the unpacked ones that remain, else the declared
    /// packed ones that do.
    pub(super) fn remaining_dimensions(&self, handle: Handle) -> std::ops::Range<usize> {
        let Some(selection) = self.selection(handle) else {
            return 0..0;
        };
        let end = if selection.is_array() {
            selection.unpacked()
        } else {
            selection.unpacked() + selection.shape.ty.packed.len()
        };
        selection.depth..end
    }

    /// The indices and the part select that follow the object's name.
    pub(super) fn selection_suffix(&self, handle: Handle) -> Result<String, Unavailable> {
        let selection = self.read(handle)?;
        let mut offset = selection.offset;
        let mut indices = Vec::with_capacity(selection.depth);
        for dim in selection.shape.dims[..selection.depth].iter().rev() {
            let size = u64::try_from(dim.size()).map_err(|_| Unavailable::Unsupported)?;
            let index = dim
                .range()
                .start()
                .checked_add_unsigned(offset % size)
                .ok_or(Unavailable::Unsupported)?;
            indices.push(format!("[{index}]"));
            offset /= size;
        }
        indices.reverse();
        if let Some(part) = selection.part {
            indices.push(part.to_string());
        }
        Ok(indices.concat())
    }
}

/// The object a selection starts from, with the indices consumed.
fn position(handle: Handle) -> Option<(ObjectId, usize, u64)> {
    match handle {
        Handle::Object(object) => Some((object, 0, 0)),
        Handle::Select {
            object,
            depth,
            offset,
            ..
        } => Some((object, usize::try_from(depth).ok()?, offset)),
        _ => None,
    }
}

/// Splits the selects off the last name of a hierarchical name. `None` when
/// it has none or they are not well formed. The indices of the names before
/// it are of instances and generate blocks and stay.
fn split_selects(name: &str) -> Option<(&str, Vec<Select>)> {
    let mut start = 0;
    loop {
        let segment = &name[start..];
        // An escaped identifier ends at white space and may hold brackets.
        let end = if segment.starts_with('\\') {
            segment.find(char::is_whitespace)?
        } else {
            segment.find(['.', '[']).unwrap_or(segment.len())
        };
        let base = &name[..start + segment[..end].trim_end().len()];
        let mut rest = segment[end..].trim_start();
        let mut selects = Vec::new();
        while let Some(select) = rest.strip_prefix('[') {
            let (inner, after) = select.split_once(']')?;
            selects.push(inner);
            rest = after.trim_start();
        }
        if rest.is_empty() {
            let selects: Option<Vec<_>> = selects.into_iter().map(parse_select).collect();
            return selects
                .filter(|selects| !selects.is_empty())
                .map(|selects| (base, selects));
        }
        start = name.len() - rest.strip_prefix('.')?.len();
    }
}

/// An index or a `left:right` of decimal numbers.
fn parse_select(text: &str) -> Option<Select> {
    let number = |text: &str| {
        let text = text.trim();
        (!text.starts_with('+'))
            .then(|| text.parse::<i64>().ok())
            .flatten()
    };
    Some(match text.split_once(':') {
        Some((left, right)) => Select::Part(number(left)?, number(right)?),
        None => Select::Index(number(text)?),
    })
}
