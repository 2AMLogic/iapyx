//! Read-only lookup of the objects of an elaborated [`Design`], in the terms
//! of the VPI object model (IEEE 1800-2017 clauses 36 and 37): find an object
//! by name, iterate a relationship and read a property.
//!
//! This is what the VPI routines will answer from, with the handles of
//! [`handles`] and the pending callbacks of [`callbacks`]. The lookup holds no
//! C interface, no simulated time and no values. The behaviour, the reported types and the
//! differences from the reference simulators are in `docs/vpi.md`, under
//! "Object lookup".
//!
//! Elements, slices, bits and part selects of nets and variables are found by
//! name ([`Lookup::find`]) or by index ([`Lookup::index`]).
//!
//! ```
//! use iapyx::design::SourceUnit;
//! use iapyx::elab::{elaborate, SourceFile};
//! use iapyx::vpi::{Lookup, ObjectType};
//! use std::sync::Arc;
//!
//! let text = "module m(input wire [3:0] a); endmodule\n";
//! let unit = SourceUnit::file("m.v", Arc::from(text));
//! let elaborated = elaborate(
//!     vec![SourceFile::with_source(iapyx_syntax::parse(text), unit)],
//!     None,
//! );
//! let lookup = Lookup::new(&elaborated.design);
//! let a = lookup.find(None, "m.a").unwrap();
//! assert_eq!(lookup.object_type(a), Ok(ObjectType::Net));
//! assert_eq!(lookup.size(a), Ok(4));
//! ```

pub mod callbacks;
pub mod handles;
mod select;

use std::collections::HashMap;
use std::iter::FusedIterator;

use crate::design::{
    Const, DefKind, Design, Dim, Direction, Element, Found, GateKind, InstanceId, ObjKind,
    ObjectId, ScopeId, ScopeKind, TimeScale, Type,
};

/// An object of the design. A handle stays valid as long as its design.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    /// A module, interface, program, gate or primitive instance.
    Instance(InstanceId),
    /// A generate block, a block of statements or a subroutine.
    Scope(ScopeId),
    /// A net, a variable, a parameter, a specparam or an event.
    Object(ObjectId),
    /// One declared dimension of an object, counted from the leftmost over
    /// the unpacked dimensions and then the packed ones.
    Range { object: ObjectId, dimension: usize },
    /// An element, a slice or a bit of a net or a variable: what the first
    /// `depth` indices select. [`Lookup::index`] makes one.
    Select {
        object: ObjectId,
        /// The indices consumed, unpacked dimensions first.
        depth: u32,
        /// Where the selection is among all of this depth, row by row.
        offset: u64,
        /// Whether unpacked dimensions remain, so that it holds no value.
        array: bool,
    },
    /// A part select `[left:right]` of the dimension that follows the `depth`
    /// consumed indices. [`Lookup::find`] makes one.
    Part {
        object: ObjectId,
        depth: u32,
        offset: u64,
        left: i64,
        right: i64,
    },
}

/// The object types the lookup reports, a subset of the table in
/// `docs/vpi.md`, and `vpiRange` for the handle of a dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectType {
    Module,
    Interface,
    Gate,
    Switch,
    GenScope,
    Net,
    NetArray,
    IntegerNet,
    IntNet,
    ByteNet,
    ShortIntNet,
    LongIntNet,
    RealNet,
    Reg,
    RegArray,
    BitVar,
    IntegerVar,
    IntVar,
    ByteVar,
    ShortIntVar,
    LongIntVar,
    RealVar,
    StringVar,
    Parameter,
    Range,
    NetBit,
    RegBit,
    PartSelect,
}

impl ObjectType {
    /// Every type, in the order of the declaration.
    pub const ALL: [ObjectType; 28] = [
        ObjectType::Module,
        ObjectType::Interface,
        ObjectType::Gate,
        ObjectType::Switch,
        ObjectType::GenScope,
        ObjectType::Net,
        ObjectType::NetArray,
        ObjectType::IntegerNet,
        ObjectType::IntNet,
        ObjectType::ByteNet,
        ObjectType::ShortIntNet,
        ObjectType::LongIntNet,
        ObjectType::RealNet,
        ObjectType::Reg,
        ObjectType::RegArray,
        ObjectType::BitVar,
        ObjectType::IntegerVar,
        ObjectType::IntVar,
        ObjectType::ByteVar,
        ObjectType::ShortIntVar,
        ObjectType::LongIntVar,
        ObjectType::RealVar,
        ObjectType::StringVar,
        ObjectType::Parameter,
        ObjectType::Range,
        ObjectType::NetBit,
        ObjectType::RegBit,
        ObjectType::PartSelect,
    ];

    /// The number `vpi_get(vpiType)` returns (IEEE 1800-2017 annexes K and M).
    pub fn number(self) -> i32 {
        self.constant().0
    }

    /// The name `vpi_get_str(vpiType)` returns.
    pub fn name(self) -> &'static str {
        self.constant().1
    }

    fn constant(self) -> (i32, &'static str) {
        match self {
            ObjectType::Module => (32, "vpiModule"),
            ObjectType::Interface => (601, "vpiInterface"),
            ObjectType::Gate => (21, "vpiGate"),
            ObjectType::Switch => (55, "vpiSwitch"),
            ObjectType::GenScope => (134, "vpiGenScope"),
            ObjectType::Net => (36, "vpiNet"),
            ObjectType::NetArray => (114, "vpiNetArray"),
            ObjectType::IntegerNet => (681, "vpiIntegerNet"),
            ObjectType::IntNet => (530, "vpiIntNet"),
            ObjectType::ByteNet => (528, "vpiByteNet"),
            ObjectType::ShortIntNet => (529, "vpiShortIntNet"),
            ObjectType::LongIntNet => (531, "vpiLongIntNet"),
            ObjectType::RealNet => (527, "vpiRealNet"),
            // `vpiLogicVar` is the same number.
            ObjectType::Reg => (48, "vpiReg"),
            ObjectType::RegArray => (116, "vpiRegArray"),
            ObjectType::BitVar => (620, "vpiBitVar"),
            ObjectType::IntegerVar => (25, "vpiIntegerVar"),
            ObjectType::IntVar => (612, "vpiIntVar"),
            ObjectType::ByteVar => (614, "vpiByteVar"),
            ObjectType::ShortIntVar => (611, "vpiShortIntVar"),
            ObjectType::LongIntVar => (610, "vpiLongIntVar"),
            ObjectType::RealVar => (47, "vpiRealVar"),
            ObjectType::StringVar => (616, "vpiStringVar"),
            ObjectType::Parameter => (41, "vpiParameter"),
            ObjectType::Range => (115, "vpiRange"),
            ObjectType::NetBit => (37, "vpiNetBit"),
            // `vpiVarBit` is the same number.
            ObjectType::RegBit => (49, "vpiRegBit"),
            ObjectType::PartSelect => (42, "vpiPartSelect"),
        }
    }
}

/// A one-to-many relationship, the first argument of `vpi_iterate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relation {
    /// `vpiInstance`: the module and interface instances.
    Instance,
    /// `vpiInternalScope`: the instances and then the generate blocks.
    InternalScope,
    /// `vpiVariables`: every variable and variable array.
    Variables,
    /// `vpiPrimitive`: the gates and switches.
    Primitive,
    /// `vpiRange`: the declared dimensions of an object.
    Range,
    /// A relationship named after the type it yields, such as `vpiModule`,
    /// `vpiNet` or `vpiParameter`.
    Type(ObjectType),
}

/// Why a property has no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The object has no such property.
    Inapplicable,
    /// The object has one, or may have, and the lookup does not give it yet.
    Unsupported,
}

/// The items of an iteration, in order. An empty one is what `vpi_iterate`
/// answers with NULL.
#[derive(Debug)]
pub struct Items(std::vec::IntoIter<Handle>);

impl Iterator for Items {
    type Item = Handle;

    fn next(&mut self) -> Option<Handle> {
        self.0.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for Items {}
impl FusedIterator for Items {}

/// The lookup over one design.
#[derive(Debug)]
pub struct Lookup<'d> {
    design: &'d Design,
    /// The instances each scope holds, in the order of the design.
    instances: HashMap<ScopeId, Vec<InstanceId>>,
    /// The generate blocks each scope holds, in the order of the design.
    blocks: HashMap<ScopeId, Vec<ScopeId>>,
}

impl<'d> Lookup<'d> {
    pub fn new(design: &'d Design) -> Self {
        let mut instances: HashMap<_, Vec<_>> = HashMap::new();
        for (index, instance) in design.instances().iter().enumerate() {
            if let Some(parent) = instance.parent_scope {
                let id = InstanceId::from(index as u32);
                instances.entry(parent).or_default().push(id);
            }
        }
        let mut blocks: HashMap<_, Vec<_>> = HashMap::new();
        for (index, scope) in design.scopes().iter().enumerate() {
            if let (ScopeKind::Generate, Some(parent)) = (scope.kind, scope.parent) {
                let id = ScopeId::from(index as u32);
                blocks.entry(parent).or_default().push(id);
            }
        }
        Lookup {
            design,
            instances,
            blocks,
        }
    }

    /// Finds an object by name: a full hierarchical name from a root without
    /// a `reference`, else a name relative to the scope `reference` is. It
    /// does not search upward. The name of a net or a variable may be
    /// followed by indices, `grid[1][2]`, and a part select, `bus[5:2]`.
    pub fn find(&self, reference: Option<Handle>, name: &str) -> Option<Handle> {
        self.find_declared(reference, name)
            .or_else(|| self.find_selected(reference, name))
    }

    /// Finds what the design itself has a name for.
    fn find_declared(&self, reference: Option<Handle>, name: &str) -> Option<Handle> {
        let found = match reference {
            None => self.design.find(name),
            Some(reference) => self.design.find_in(self.scope_of(reference)?, name),
        }?;
        Some(match found {
            Found::Instance(id) => Handle::Instance(id),
            Found::Object(id) => Handle::Object(id),
            Found::Scope(id) => {
                let scope = self.design.scope(id);
                if scope.kind == ScopeKind::Instance {
                    Handle::Instance(scope.instance)
                } else {
                    Handle::Scope(id)
                }
            }
        })
    }

    /// The objects in a relationship with `reference`; without one, the roots
    /// for [`Relation::Instance`] and the relationships of instance types.
    pub fn iterate(&self, reference: Option<Handle>, relation: Relation) -> Items {
        let items = match (reference, relation) {
            (None, Relation::Instance | Relation::Type(_)) => self
                .design
                .roots()
                .iter()
                .map(|&id| Handle::Instance(id))
                .filter(|&root| self.selects(root, relation))
                .collect(),
            (None, _) => Vec::new(),
            (Some(Handle::Object(object)), Relation::Range) => (0..self.dimensions(object).len())
                .map(|dimension| Handle::Range { object, dimension })
                .collect(),
            (Some(selected @ Handle::Select { object, .. }), Relation::Range) => self
                .remaining_dimensions(selected)
                .map(|dimension| Handle::Range { object, dimension })
                .collect(),
            (Some(reference), _) => self
                .scope_of(reference)
                .map_or_else(Vec::new, |scope| self.members(scope, relation)),
        };
        Items(items.into_iter())
    }

    /// The type of an object. A block of statements, a subroutine, a program,
    /// a user-defined primitive, an event, a specparam, a type parameter, a
    /// `time` or `shortreal` variable or net and a `bit` net have no type the
    /// lookup reports.
    pub fn object_type(&self, handle: Handle) -> Result<ObjectType, Unavailable> {
        match handle {
            Handle::Instance(id) => match self.def_kind(id) {
                DefKind::Module | DefKind::Macromodule => Ok(ObjectType::Module),
                DefKind::Interface => Ok(ObjectType::Interface),
                DefKind::Gate(gate) => Ok(gate_type(gate)),
                DefKind::Program | DefKind::Udp => Err(Unavailable::Unsupported),
            },
            Handle::Scope(id) => match self.design.scope(id).kind {
                ScopeKind::Generate => Ok(ObjectType::GenScope),
                _ => Err(Unavailable::Unsupported),
            },
            Handle::Object(id) => {
                let object = self.design.object(id);
                let ty = self.design.r#type(object.ty);
                let array = !ty.unpacked.is_empty();
                match object.kind {
                    ObjKind::Param {
                        value: Some(Const::Type(_)),
                        ..
                    } => Err(Unavailable::Unsupported),
                    ObjKind::Param { .. } => Ok(ObjectType::Parameter),
                    ObjKind::Net(_) if array => Ok(ObjectType::NetArray),
                    ObjKind::Net(_) => net_type(ty.element).ok_or(Unavailable::Unsupported),
                    ObjKind::Var => variable_type(ty.element)
                        .map(|scalar| if array { ObjectType::RegArray } else { scalar })
                        .ok_or(Unavailable::Unsupported),
                    ObjKind::Specparam { .. } | ObjKind::Event => Err(Unavailable::Unsupported),
                }
            }
            Handle::Range { .. } => Ok(ObjectType::Range),
            Handle::Select { .. } | Handle::Part { .. } => self.selection_type(handle),
        }
    }

    /// `vpiSize`: the elements of an unpacked array or of a dimension, else
    /// the bits of a net, a variable or a parameter.
    pub fn size(&self, handle: Handle) -> Result<u64, Unavailable> {
        match handle {
            Handle::Object(id) => {
                let ty = self.data_type(id)?;
                if !ty.unpacked.is_empty() {
                    ty.elements().ok_or(Unavailable::Unsupported)
                } else if ty.element == Element::String {
                    // The characters it holds, which only a run knows.
                    Err(Unavailable::Unsupported)
                } else {
                    ty.width().ok_or(Unavailable::Inapplicable)
                }
            }
            Handle::Range { .. } => {
                let size = self.bounds(handle)?.size();
                u64::try_from(size).map_err(|_| Unavailable::Unsupported)
            }
            Handle::Select { .. } | Handle::Part { .. } => self.selection_size(handle),
            // A primitive's size is the number of its inputs.
            Handle::Instance(id) if matches!(self.def_kind(id), DefKind::Gate(_)) => {
                Err(Unavailable::Unsupported)
            }
            _ => Err(Unavailable::Inapplicable),
        }
    }

    /// `vpiVector`: whether a net, a variable or a parameter, or each element
    /// of an array of them, has a packed range or is of an integer type.
    pub fn is_vector(&self, handle: Handle) -> Result<bool, Unavailable> {
        match handle {
            Handle::Object(id) => Ok(self.data_type(id)?.select_range().is_some()),
            Handle::Select { .. } | Handle::Part { .. } => self.selection_is_vector(handle),
            _ => Err(Unavailable::Inapplicable),
        }
    }

    /// `vpiSigned`: of the object, or of each element of an array.
    pub fn is_signed(&self, handle: Handle) -> Result<bool, Unavailable> {
        match handle {
            Handle::Object(id) => Ok(self.data_type(id)?.signed),
            Handle::Select { .. } | Handle::Part { .. } => self.selection_is_signed(handle),
            _ => Err(Unavailable::Inapplicable),
        }
    }

    /// `vpiName`: the local name, without the backslash and the white space
    /// of an escaped identifier (IEEE 1800-2017 §5.6.1), with the indices of
    /// a selection.
    pub fn name(&self, handle: Handle) -> Result<String, Unavailable> {
        match handle {
            Handle::Select { object, .. } | Handle::Part { object, .. } => {
                let name = self.name(Handle::Object(object))?;
                Ok(name + &self.selection_suffix(handle)?)
            }
            _ => self.declared_name(handle).map(identifier),
        }
    }

    /// `vpiFullName`: the hierarchical name from the root. An escaped
    /// identifier keeps its spelling, so [`Self::find`] reads the name back.
    pub fn full_name(&self, handle: Handle) -> Result<String, Unavailable> {
        if let Handle::Select { object, .. } | Handle::Part { object, .. } = handle {
            let name = self.full_name(Handle::Object(object))?;
            return Ok(name + &self.selection_suffix(handle)?);
        }
        self.declared_name(handle)?;
        match handle {
            Handle::Instance(id) => Ok(self.design.instance_path(id)),
            Handle::Scope(id) => Ok(self.design.scope_path(id)),
            Handle::Object(id) => Ok(self.design.object_path(id)),
            Handle::Range { .. } | Handle::Select { .. } | Handle::Part { .. } => {
                Err(Unavailable::Inapplicable)
            }
        }
    }

    /// `vpiDefName`: the definition an instance is of.
    pub fn def_name(&self, handle: Handle) -> Result<String, Unavailable> {
        match handle {
            Handle::Instance(id) => {
                let def = self.design.instance(id).def;
                Ok(identifier(&self.design.def(def).name))
            }
            _ => Err(Unavailable::Inapplicable),
        }
    }

    /// `vpiTimePrecision` with a NULL handle: the global time precision of
    /// [`Design::time_precision`], as a power of ten of a second.
    pub fn time_precision(&self) -> i32 {
        self.design
            .time_precision()
            .unwrap_or(TimeScale::DEFAULT.precision)
            .exponent()
    }

    /// The direction of a port, from the design; VPI gives it on a `vpiPort`
    /// object, which the lookup does not have.
    pub fn port_direction(&self, handle: Handle) -> Option<Direction> {
        match handle {
            Handle::Object(id) => self.design.object(id).port,
            _ => None,
        }
    }

    /// `vpiLeftRange` and `vpiRightRange`, as declared: of a dimension, or of
    /// an object the leftmost unpacked one of an array and else the leftmost
    /// packed one, `[31:0]` for an `integer`. A selection has those of what
    /// remains of it, and a part select its own.
    pub fn bounds(&self, handle: Handle) -> Result<Dim, Unavailable> {
        match handle {
            Handle::Object(id) => {
                let ty = self.data_type(id)?;
                ty.unpacked
                    .first()
                    .copied()
                    .or_else(|| ty.select_range())
                    .ok_or(Unavailable::Inapplicable)
            }
            // The unpacked dimensions and then the packed ones, so that the
            // ranges of an object and of its selections share one numbering.
            Handle::Range { object, dimension } => {
                let ty = self.data_type(object)?;
                ty.unpacked
                    .iter()
                    .chain(&ty.packed)
                    .nth(dimension)
                    .copied()
                    .ok_or(Unavailable::Inapplicable)
            }
            Handle::Select { .. } | Handle::Part { .. } => self.selection_bounds(handle),
            _ => Err(Unavailable::Inapplicable),
        }
    }

    /// The type of an object that holds data.
    fn data_type(&self, id: ObjectId) -> Result<&'d Type, Unavailable> {
        let object = self.design.object(id);
        let ty = self.design.r#type(object.ty);
        match (&object.kind, ty.element) {
            (ObjKind::Event, _) => Err(Unavailable::Inapplicable),
            // A type parameter holds a type and no data.
            (
                ObjKind::Param {
                    value: Some(Const::Type(_)),
                    ..
                },
                _,
            ) => Err(Unavailable::Unsupported),
            (_, Element::Error) => Err(Unavailable::Unsupported),
            _ => Ok(ty),
        }
    }

    /// The dimensions `vpiRange` iterates: the unpacked ones of an array, else
    /// the packed ones (IEEE 1800-2017 §37.16 and §37.17).
    fn dimensions(&self, id: ObjectId) -> &'d [Dim] {
        match self.data_type(id) {
            Ok(ty) if ty.unpacked.is_empty() => &ty.packed,
            Ok(ty) => &ty.unpacked,
            Err(_) => &[],
        }
    }

    fn def_kind(&self, id: InstanceId) -> DefKind {
        self.design.def(self.design.instance(id).def).kind
    }

    fn scope_of(&self, handle: Handle) -> Option<ScopeId> {
        match handle {
            Handle::Instance(id) => self.design.instance(id).scope,
            Handle::Scope(id) => Some(id),
            Handle::Object(_)
            | Handle::Range { .. }
            | Handle::Select { .. }
            | Handle::Part { .. } => None,
        }
    }

    /// Whether a relationship takes an object, by its type.
    fn selects(&self, handle: Handle, relation: Relation) -> bool {
        use ObjectType::{Gate, GenScope, Interface, Module, Switch};
        let Ok(ty) = self.object_type(handle) else {
            return false;
        };
        match relation {
            Relation::Instance => matches!(ty, Module | Interface),
            Relation::InternalScope => matches!(ty, Module | Interface | GenScope),
            Relation::Variables => {
                matches!(handle, Handle::Object(id) if self.design.object(id).kind == ObjKind::Var)
            }
            Relation::Primitive => matches!(ty, Gate | Switch),
            Relation::Range => false,
            Relation::Type(wanted) => ty == wanted,
        }
    }

    /// What a scope holds in a relationship: instances, then generate blocks,
    /// then objects.
    fn members(&self, scope: ScopeId, relation: Relation) -> Vec<Handle> {
        let instances = self.instances.get(&scope).into_iter().flatten();
        let blocks = self.blocks.get(&scope).into_iter().flatten();
        let objects = &self.design.scope(scope).objects;
        instances
            .map(|&id| Handle::Instance(id))
            .chain(blocks.map(|&id| Handle::Scope(id)))
            .chain(objects.iter().map(|&id| Handle::Object(id)))
            .filter(|&handle| self.selects(handle, relation))
            .collect()
    }

    /// The name the design holds, where the object has one.
    fn declared_name(&self, handle: Handle) -> Result<&'d str, Unavailable> {
        let name = match handle {
            Handle::Instance(id) => &self.design.instance(id).name,
            Handle::Scope(id) => &self.design.scope(id).name,
            Handle::Object(id) => &self.design.object(id).name,
            Handle::Range { .. } | Handle::Select { .. } | Handle::Part { .. } => {
                return Err(Unavailable::Inapplicable)
            }
        };
        if name.is_empty() {
            Err(Unavailable::Inapplicable)
        } else {
            Ok(name)
        }
    }
}

/// The identifier a name of the design spells: an escaped one without its
/// backslash and white space, the index of an array element kept.
fn identifier(name: &str) -> String {
    match name.strip_prefix('\\') {
        Some(escaped) => match escaped.split_once(char::is_whitespace) {
            Some((identifier, index)) => format!("{identifier}{}", index.trim()),
            None => escaped.to_owned(),
        },
        None => name.to_owned(),
    }
}

/// The type of a net that is no array.
fn net_type(element: Element) -> Option<ObjectType> {
    Some(match element {
        Element::Logic => ObjectType::Net,
        Element::Integer => ObjectType::IntegerNet,
        Element::Int => ObjectType::IntNet,
        Element::Byte => ObjectType::ByteNet,
        Element::ShortInt => ObjectType::ShortIntNet,
        Element::LongInt => ObjectType::LongIntNet,
        Element::Real | Element::RealTime => ObjectType::RealNet,
        Element::Bit
        | Element::Time
        | Element::ShortReal
        | Element::String
        | Element::Event
        | Element::Error => return None,
    })
}

/// The type of a variable that is no array.
fn variable_type(element: Element) -> Option<ObjectType> {
    Some(match element {
        Element::Logic => ObjectType::Reg,
        Element::Bit => ObjectType::BitVar,
        Element::Integer => ObjectType::IntegerVar,
        Element::Int => ObjectType::IntVar,
        Element::Byte => ObjectType::ByteVar,
        Element::ShortInt => ObjectType::ShortIntVar,
        Element::LongInt => ObjectType::LongIntVar,
        Element::Real | Element::RealTime => ObjectType::RealVar,
        Element::String => ObjectType::StringVar,
        Element::Time | Element::ShortReal | Element::Event | Element::Error => return None,
    })
}

/// Whether a primitive is a gate or a switch (IEEE 1800-2017 clause 28).
fn gate_type(gate: GateKind) -> ObjectType {
    use GateKind::*;
    match gate {
        And | Nand | Or | Nor | Xor | Xnor | Buf | Not | Bufif0 | Bufif1 | Notif0 | Notif1
        | Pullup | Pulldown => ObjectType::Gate,
        Nmos | Pmos | Cmos | Rnmos | Rpmos | Rcmos | Tran | Tranif0 | Tranif1 | Rtran
        | Rtranif0 | Rtranif1 => ObjectType::Switch,
    }
}
