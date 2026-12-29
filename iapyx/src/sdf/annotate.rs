//! Annotates an elaborated design with the delay and timing-check tables of
//! an SDF file: the match between the two tables that IEEE 1364-2001 §16.2
//! defines, on the semantics of OVI SDF 3.0, chapter 2 ("The Annotator") and
//! chapter 3 ("Using the Standard Delay Format").
//!
//! [`annotate`] takes the result of [`crate::elab::elaborate_for_sdf`],
//! the tables [`super::read`] gives, the
//! instance the file is applied at and the member of `min:typ:max` a run
//! uses. It returns, in femtoseconds at that corner, the delay of each of
//! the twelve transitions of every module path and interconnect of the
//! design, the pulse limits of every path, the limit of every timing check
//! and the value of every annotated specparam, and one [`Warning`] per entry
//! that matched nothing. A value the file does not mention keeps what the
//! design gives it, read in its module's time unit and rounded to its
//! precision; a module without a time scale is read in seconds. The design
//! and the tables are not changed.
//!
//! An `IOPATH` matches a module path by its ports, its edge and its
//! condition (SDF 3.0 §3-19, §3-20; IEEE 1364-2001 §16.2.1): an entry
//! without a `COND` annotates every path between the two ports, the
//! conditional ones too; a `COND` annotates the `if` paths whose expression
//! it spells the same, white space apart, and a `CONDELSE` the `ifnone`
//! path. A port with a bit or part select matches the terminals that share a
//! bit with it, and both ends of an entry belong to one arc of the path: a
//! bit of a source to a bit of a destination, the corresponding one where the
//! path is parallel (`=>`). An entry that selects only some arcs of a path
//! leaves the others as they are ([`PathTiming::arcs`]).
//!
//! `LABEL` entries are read before all the others, so that the delays and
//! limits that read an annotated specparam see its new value and an explicit
//! entry for them still wins. An expression that reads one, directly or
//! through other specparams, is evaluated again by the constant reader of
//! elaboration at the same corner, with the annotated values in place of the
//! declared ones (IEEE 1364-2001 §16.2.3). An annotated value is a time in the
//! unit of its module: a real where the specparam was declared as one or the
//! value has a fraction, else an integer, converted to the range the
//! specparam declares. An expression that then has no value is unknown, with a
//! warning. A timing check entry matches by its type, its terminals, its edges
//! and its conditions (SDF 3.0 §3-27, §3-28; IEEE 1364-2001 §16.2.2): an
//! edge or a condition the entry carries must be the check's own, and one it
//! does not carry matches any. A `SETUPHOLD` reaches `$setup`, `$hold` and
//! `$setuphold`, a `RECREM` `$recovery`, `$removal` and `$recrem` (§16.2.2,
//! Table 63): a `SCOND` or `CCOND` reaches a check that has such a condition
//! alone, and a negative value a check that takes one, `$setup`, `$hold`,
//! `$recovery` and `$removal` keeping their limit, with a warning.
//! `ABSOLUTE` replaces and `INCREMENT` adds (SDF
//! 3.0 §3-15); a timing check is always replaced. A null slot changes
//! nothing (SDF 3.0 §3-17, §3-18), and where two entries meet the later one
//! wins (SDF 3.0 §3-8).

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::Deref;

use iapyx_value::Bit;

use crate::design::{
    Const, Design, Direction, ExprId, ExprKind, InstanceId, ModulePath, ObjKind, ObjectId,
    PathCondition as DesignCondition, PathConnection, PathId, ScopeId, Select, TimeUnit,
    TimingCheckEdge, TimingCheckEvent, TimingCheckId, TimingCheckKind,
};
use crate::elab::reevaluate::{Amount, Reevaluation};
use crate::elab::SdfElaboration;
use crate::path_delay::expand_delays;
use crate::typing::scope::identifier_key;
use crate::typing::scope::DelayCorner;

use super::{
    CheckKind, CheckPort, Condition, DelayDef, DelayEntry, DelayKind, DelayMode, DelayValue, Edge,
    Femtoseconds, Instance, Label, Path, PathCondition, PathPulse, Percent, PortSpec, Position,
    SdfFile, Segment, Select as SdfSelect, TimingCheck, Value,
};

/// Which member of a `min:typ:max` triple or expression a run uses (IEEE
/// 1364-2001 §16.2; SDF 3.0 §3-18).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Corner {
    Min,
    Typ,
    Max,
}

/// One of the twelve transitions of a port, in the order SDF 3.0 §3-17 lists
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transition {
    ZeroToOne,
    OneToZero,
    ZeroToZ,
    ZToOne,
    OneToZ,
    ZToZero,
    ZeroToX,
    XToOne,
    OneToX,
    XToZero,
    XToZ,
    ZToX,
}

impl Transition {
    pub const ALL: [Transition; 12] = [
        Transition::ZeroToOne,
        Transition::OneToZero,
        Transition::ZeroToZ,
        Transition::ZToOne,
        Transition::OneToZ,
        Transition::ZToZero,
        Transition::ZeroToX,
        Transition::XToOne,
        Transition::OneToX,
        Transition::XToZero,
        Transition::XToZ,
        Transition::ZToX,
    ];
}

/// The delay of each [`Transition`], in [`Femtoseconds`]; `None` where no
/// value is known at the corner.
pub type Transitions = [Option<Femtoseconds>; 12];

/// A port of an instance, or a net, as an interconnect entry names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PortRef {
    pub instance: InstanceId,
    pub object: ObjectId,
    /// The bit or the part of the object the entry selects, as its declared
    /// indices; `None` is the whole of it.
    pub select: Option<(i64, i64)>,
}

/// Delays with their pulse limits (IEEE 1364-2001 §14.6; SDF 3.0 §3-12 to
/// §3-14, §3-18). A limit that is `None` is the delay of its transition;
/// where [`Self::reject_percent`] or [`Self::error_percent`] is set for a
/// transition, that limit is the percentage of the delay of the transition
/// that ended the pulse instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    pub delay: Transitions,
    pub reject: Transitions,
    pub error: Transitions,
    /// `PATHPULSEPERCENT`: the rejection limit, in [`Percent`].
    pub reject_percent: [Option<Percent>; 12],
    /// `PATHPULSEPERCENT`: the error limit, in [`Percent`].
    pub error_percent: [Option<Percent>; 12],
}

/// A bit of an object, counted from its least significant one.
pub type ObjectBit = (ObjectId, u64);

/// The timing of one arc of a module path that differs from the rest of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcTiming {
    pub source: ObjectBit,
    pub destination: ObjectBit,
    pub timing: Timing,
}

/// The timing of a module path. It dereferences to [`Self::whole`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathTiming {
    pub path: PathId,
    /// The timing of every arc that is not in [`Self::arcs`].
    pub whole: Timing,
    /// The arcs an entry selected apart from the others.
    pub arcs: Vec<ArcTiming>,
}

impl PathTiming {
    /// The timing from a bit of a source to a bit of a destination.
    pub fn arc(&self, source: ObjectBit, destination: ObjectBit) -> &Timing {
        self.arcs
            .iter()
            .find(|arc| arc.source == source && arc.destination == destination)
            .map_or(&self.whole, |arc| &arc.timing)
    }

    fn update(&mut self, arcs: &Arcs, change: impl Fn(&mut Timing)) {
        match arcs {
            Arcs::None => {}
            Arcs::All => {
                change(&mut self.whole);
                for arc in &mut self.arcs {
                    change(&mut arc.timing);
                }
            }
            Arcs::Only(selected) => {
                for &(source, destination) in selected {
                    let found = self
                        .arcs
                        .iter()
                        .position(|arc| arc.source == source && arc.destination == destination);
                    let index = found.unwrap_or_else(|| {
                        self.arcs.push(ArcTiming {
                            source,
                            destination,
                            timing: self.whole.clone(),
                        });
                        self.arcs.len() - 1
                    });
                    change(&mut self.arcs[index].timing);
                }
            }
        }
    }
}

impl Deref for PathTiming {
    type Target = Timing;

    fn deref(&self) -> &Timing {
        &self.whole
    }
}

/// The arcs of a module path an entry names.
enum Arcs {
    None,
    All,
    Only(Vec<(ObjectBit, ObjectBit)>),
}

/// The limits of a system timing check, in the order the check writes them,
/// and the threshold of `$width` (IEEE 1364-2001 clause 15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckTiming {
    pub check: TimingCheckId,
    pub limits: Vec<Option<Femtoseconds>>,
    pub threshold: Option<Femtoseconds>,
}

/// An interconnect delay: between a source port and a load port
/// (`INTERCONNECT`), at a load port alone (`PORT`), or over a net
/// (`NETDELAY`) (IEEE 1364-2001 §16.2.4; SDF 3.0 §3-22, §3-23). It
/// dereferences to [`Self::timing`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interconnect {
    /// `None` for `PORT` and `NETDELAY`.
    pub source: Option<PortRef>,
    pub load: PortRef,
    pub timing: Timing,
}

impl Deref for Interconnect {
    type Target = Timing;

    fn deref(&self) -> &Timing {
        &self.timing
    }
}

/// The value of a specparam a `LABEL` entry annotates (IEEE 1364-2001
/// §16.2.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelValue {
    pub object: ObjectId,
    pub value: Option<Femtoseconds>,
    /// Where the first entry that annotated it starts.
    pub position: Position,
}

/// An entry that matched nothing, or that breaks a rule of the
/// specification, with where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub position: Position,
    pub message: String,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Position { line, column } = self.position;
        write!(f, "{line}:{column}: {}", self.message)
    }
}

/// How many entries of each kind annotated something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub iopath: usize,
    pub interconnect: usize,
    pub port: usize,
    pub device: usize,
    pub net_delay: usize,
    pub path_pulse: usize,
    pub path_pulse_percent: usize,
    pub setup: usize,
    pub hold: usize,
    pub setup_hold: usize,
    pub recovery: usize,
    pub removal: usize,
    pub recrem: usize,
    pub skew: usize,
    pub width: usize,
    pub period: usize,
    pub no_change: usize,
    pub label: usize,
}

/// What one SDF file gives a design at one corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    /// Every module path of the design, by the index of its [`PathId`].
    pub paths: Vec<PathTiming>,
    /// Every system timing check of the design, by the index of its
    /// [`TimingCheckId`].
    pub checks: Vec<CheckTiming>,
    /// The interconnect entries that matched, a later entry merged into an
    /// earlier one of the same ports.
    pub interconnects: Vec<Interconnect>,
    pub labels: Vec<LabelValue>,
    pub warnings: Vec<Warning>,
    pub counts: Counts,
    pub corner: Corner,
}

impl Annotation {
    /// The timing of a module path.
    pub fn path(&self, id: PathId) -> &PathTiming {
        &self.paths[id.index()]
    }

    /// The limits of a system timing check.
    pub fn check(&self, id: TimingCheckId) -> &CheckTiming {
        &self.checks[id.index()]
    }
}

/// Annotates the design of `input` with `file` at `scope`, the instance `$sdf_annotate`
/// names, or the one the call stands in (IEEE 1364-2001 §17.2.9): the cell
/// without an `INSTANCE` path is that instance and the paths of the others
/// start there (SDF 3.0 §3-9, §3-10). A cell with `INSTANCE *` annotates
/// every instance of its cell type below `scope`, itself included (SDF 3.0
/// §3-10, §3-11). Every time is read at `corner`.
pub fn annotate(
    input: &SdfElaboration,
    file: &SdfFile,
    scope: InstanceId,
    corner: Corner,
) -> Annotation {
    let design = &input.design;
    let delay_corner = match corner {
        Corner::Min => DelayCorner::Min,
        Corner::Typ => DelayCorner::Typ,
        Corner::Max => DelayCorner::Max,
    };
    let mut annotator = Annotator {
        design,
        corner,
        paths: Vec::new(),
        checks: Vec::new(),
        interconnects: Vec::new(),
        labels: Vec::new(),
        reevaluation: Reevaluation::new(input, delay_corner),
        warnings: Vec::new(),
        counts: Counts::default(),
        on_ports: Vec::new(),
        nets: None,
    };
    let subtree = subtree(design, scope);
    let mut cells = Vec::new();
    for cell in &file.cells {
        let instances = match &cell.instance {
            Instance::Here => vec![scope],
            Instance::Wildcard => subtree
                .iter()
                .copied()
                .filter(|instance| {
                    same_name(
                        &design.def(design.instance(*instance).def).name,
                        &cell.cell_type,
                    )
                })
                .collect(),
            Instance::Path(path) => match resolve_instance(design, scope, path) {
                Ok(instance) => vec![instance],
                Err(reason) => {
                    let mut positions: Vec<Position> = cell
                        .labels
                        .iter()
                        .map(|label| label.position)
                        .chain(cell.delays.iter().map(|entry| entry.position))
                        .chain(cell.checks.iter().map(|check| check.position))
                        .collect();
                    if positions.is_empty() {
                        positions.push(cell.position);
                    }
                    for position in positions {
                        annotator.warn(position, format!("no instance {reason}"));
                    }
                    continue;
                }
            },
        };
        for instance in &instances {
            let found = design.def(design.instance(*instance).def);
            if !same_name(&found.name, &cell.cell_type) {
                // The region's name must agree with `CELLTYPE` (SDF 3.0
                // §3-9).
                annotator.warn(
                    cell.position,
                    format!(
                        "{} is an instance of {}, not of {}",
                        design.instance_path(*instance),
                        found.name,
                        cell.cell_type
                    ),
                );
            }
        }
        for label in &cell.labels {
            annotator.label_entry(&instances, label);
        }
        cells.push((cell, instances));
    }
    annotator.declared_timing();
    for (cell, instances) in &cells {
        for entry in &cell.delays {
            annotator.delay_entry(instances, entry);
        }
        for check in &cell.checks {
            annotator.check_entry(instances, check);
        }
    }
    annotator.check_mixing(file);
    Annotation {
        paths: annotator.paths,
        checks: annotator.checks,
        interconnects: annotator.interconnects,
        labels: annotator.labels,
        warnings: annotator.warnings,
        counts: annotator.counts,
        corner,
    }
}

/// The time unit and precision the delays of an instance are written in
/// (IEEE 1364-2001 clause 19).
#[derive(Clone, Copy, Debug)]
struct Scale {
    unit_fs: f64,
    precision_fs: f64,
}

impl Scale {
    fn of(design: &Design, instance: InstanceId) -> Scale {
        // A module with no scale is read in the default, one second.
        let (unit, precision) = match design.instance(instance).time_scale {
            Some(scale) => (scale.unit, scale.precision),
            None => (
                crate::design::Scale {
                    magnitude: 1,
                    unit: TimeUnit::S,
                },
                crate::design::Scale {
                    magnitude: 1,
                    unit: TimeUnit::S,
                },
            ),
        };
        Scale {
            unit_fs: unit.femtoseconds() as f64,
            precision_fs: precision.femtoseconds() as f64,
        }
    }

    /// A value in the unit as femtoseconds at the precision: a fraction of
    /// the precision is rounded to the nearest one, away from zero at a
    /// half (IEEE 1364-2001 clause 19).
    fn femtoseconds(self, units: f64) -> Option<Femtoseconds> {
        let fs = units * self.unit_fs;
        let steps = (fs / self.precision_fs).abs().round() * self.precision_fs;
        let fs = steps.copysign(fs);
        (fs.is_finite() && fs.abs() <= i64::MAX as f64).then_some(fs as i64)
    }

    /// A constant of the design; `None` for one with an unknown bit or that
    /// is no number.
    fn of_const(self, value: &Const) -> Option<Femtoseconds> {
        match self.amount_of(value)? {
            // A whole number of units is a whole number of precision steps.
            Amount::Whole(units) => self.exact(units),
            Amount::Fraction(units) => self.femtoseconds(units),
        }
    }

    /// The units a constant holds, before any rounding.
    fn amount_of(self, value: &Const) -> Option<Amount> {
        Some(match value {
            Const::Int { value, signed } => {
                let bits = value.to_u128()?;
                if *signed {
                    Amount::Whole(sign_extended(bits, value.width()))
                } else {
                    Amount::Whole(i128::try_from(bits).ok()?)
                }
            }
            Const::Real(value) => Amount::Fraction(*value),
            Const::Time { value, unit } => {
                Amount::Fraction(value * 10f64.powi(unit.exponent() + 15) / self.unit_fs)
            }
            Const::Fill(_) | Const::Str(_) | Const::Type(_) | Const::Array(_) => return None,
        })
    }

    /// The femtoseconds of a whole number of units.
    fn exact(self, units: i128) -> Option<Femtoseconds> {
        let fs = units.checked_mul(self.unit_fs as i128)?;
        Femtoseconds::try_from(fs).ok()
    }

    /// An annotated time in the unit.
    fn units(self, fs: Femtoseconds) -> Amount {
        let (fs, unit) = (i128::from(fs), self.unit_fs as i128);
        if fs % unit == 0 {
            Amount::Whole(fs / unit)
        } else {
            Amount::Fraction(fs as f64 / self.unit_fs)
        }
    }

    /// The value of a specparam after an `INCREMENT`, in the unit and in
    /// femtoseconds. Neither is rounded to the precision: the delay an
    /// expression gives is.
    fn increment(self, old: Amount, by: Femtoseconds) -> Option<(Amount, Femtoseconds)> {
        let units = match (old, self.units(by)) {
            (Amount::Whole(old), Amount::Whole(by)) => Amount::Whole(old.checked_add(by)?),
            (old, by) => Amount::Fraction(old.real() + by.real()),
        };
        let fs = match units {
            Amount::Whole(units) => self.exact(units)?,
            Amount::Fraction(units) => {
                let fs = (units * self.unit_fs).round();
                (fs.is_finite() && fs.abs() <= i64::MAX as f64).then_some(fs as i64)?
            }
        };
        Some((units, fs))
    }
}

/// Which delay entries landed on one port of an instance, to report a `PORT`
/// with an `INTERCONNECT` and a `DEVICE` with an `IOPATH` on one port (SDF
/// 3.0 §3-23).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnPort {
    Port,
    Interconnect,
    NetDelay,
    Device,
    Iopath,
}

impl OnPort {
    fn keyword(self) -> &'static str {
        match self {
            OnPort::Port => "PORT",
            OnPort::Interconnect => "INTERCONNECT",
            OnPort::NetDelay => "NETDELAY",
            OnPort::Device => "DEVICE",
            OnPort::Iopath => "IOPATH",
        }
    }

    /// The kind that may not share a port with this one, and how the pair
    /// is named in a diagnostic.
    fn conflict(self) -> Option<(OnPort, &'static str)> {
        match self {
            OnPort::Port => Some((OnPort::Interconnect, "PORT with INTERCONNECT")),
            OnPort::Interconnect => Some((OnPort::Port, "PORT with INTERCONNECT")),
            OnPort::Device => Some((OnPort::Iopath, "DEVICE with IOPATH")),
            OnPort::Iopath => Some((OnPort::Device, "DEVICE with IOPATH")),
            OnPort::NetDelay => None,
        }
    }
}

struct Annotator<'a> {
    design: &'a Design,
    corner: Corner,
    paths: Vec<PathTiming>,
    checks: Vec<CheckTiming>,
    interconnects: Vec<Interconnect>,
    labels: Vec<LabelValue>,
    reevaluation: Reevaluation<'a>,
    warnings: Vec<Warning>,
    counts: Counts,
    /// The kinds that have annotated each port, in the order they came.
    on_ports: Vec<(PortRef, OnPort, Position)>,
    /// The nets the port connections of the design make, built for the first
    /// `INTERCONNECT`.
    nets: Option<Nets>,
}

impl Annotator<'_> {
    fn warn(&mut self, position: Position, message: String) {
        self.warnings.push(Warning { position, message });
    }

    /// The timing the design declares, with the specparams `LABEL` entries
    /// gave.
    fn declared_timing(&mut self) {
        let design = self.design;
        for (index, path) in design.paths().iter().enumerate() {
            let scale = Scale::of(design, path.instance);
            // A negative declared delay is zero (IEEE 1800 §30.5.1), before
            // the `x` delays are derived and before SDF adds to it.
            let delays: Vec<Option<Femtoseconds>> = self
                .eval_list(&path.delays, scale)
                .into_iter()
                .map(|delay| delay.map(|delay| delay.max(0)))
                .collect();
            // The table differs from the one of SDF in the transitions from
            // `x`.
            let transitions = expand_delays(&delays, min_opt, max_opt).unwrap_or([None; 12]);
            let mut timing = Timing::of(transitions);
            // The limits a `PATHPULSE$` specparam gives the path, before
            // SDF; without one each limit is the delay (IEEE 1364-2001
            // §14.6).
            if let Some(limits) = path.pulse_limits {
                timing.reject = [self.eval_time(limits.reject, scale); 12];
                timing.error = [self.eval_time(limits.error, scale); 12];
            }
            self.paths.push(PathTiming {
                path: PathId::from(index as u32),
                whole: timing,
                arcs: Vec::new(),
            });
        }
        for (index, check) in design.timing_checks().iter().enumerate() {
            let scale = Scale::of(design, check.instance);
            let limits = self.eval_list(&check.limits, scale);
            let threshold = check.threshold.and_then(|expr| self.eval_time(expr, scale));
            self.checks.push(CheckTiming {
                check: TimingCheckId::from(index as u32),
                limits,
                threshold,
            });
        }
    }

    fn eval_list(&mut self, exprs: &[ExprId], scale: Scale) -> Vec<Option<Femtoseconds>> {
        exprs
            .iter()
            .map(|expr| self.eval_time(*expr, scale))
            .collect()
    }

    /// A constant of a specify block at the corner: what elaboration
    /// evaluated, or, when it reads a specparam a `LABEL` changed, what the
    /// constant reader of elaboration gives with the annotated values.
    fn eval_time(&mut self, expr: ExprId, scale: Scale) -> Option<Femtoseconds> {
        let Some(label) = self.changed_expr(expr) else {
            let values = self.design.specify_facts().constants.get(&expr)?;
            return scale.of_const(values[self.corner as usize].as_ref()?);
        };
        let value = self
            .reevaluation
            .constant(expr)
            .and_then(|value| scale.of_const(&value));
        if value.is_none() {
            let name = &self.design.object(label.object).name;
            let message = format!(
                "`{}` reads specparam {name}, which LABEL changed, and has no value",
                self.design.expr_text(expr)
            );
            self.warn(label.position, message);
        }
        value
    }

    /// The first label an expression reads, used to locate a failed evaluation.
    fn changed_expr(&self, expr: ExprId) -> Option<&LabelValue> {
        if self.labels.is_empty() {
            return None;
        }
        let mut exprs = vec![expr];
        let mut objects = Vec::new();
        while let Some(expr) = exprs.pop() {
            let found = self.design.expr(expr);
            if let ExprKind::Ref(object) = found.kind {
                objects.push(object);
            }
            exprs.extend(found.operands());
        }
        self.changed_read(objects)
    }

    /// The first annotated specparam among `objects` and the specparams
    /// their declarations read.
    fn changed_read(&self, mut objects: Vec<ObjectId>) -> Option<&LabelValue> {
        let mut index = 0;
        while index < objects.len() {
            let object = objects[index];
            if let Some(label) = self.labels.iter().find(|label| label.object == object) {
                return Some(label);
            }
            for read in self
                .design
                .specify_facts()
                .specparam_reads
                .get(&object)
                .into_iter()
                .flatten()
            {
                if !objects.contains(read) {
                    objects.push(*read);
                }
            }
            index += 1;
        }
        None
    }

    /// The value of a specparam before a `LABEL` entry, as an expression
    /// reads it: converted to its type, with the values of the specparams
    /// annotated so far.
    fn specparam_value(&self, object: ObjectId, scale: Scale) -> Option<Amount> {
        if !self.labels.is_empty() && self.changed_read(vec![object]).is_some() {
            return scale.amount_of(&self.reevaluation.specparam(object)?);
        }
        let values = self.design.specify_facts().specparam_values.get(&object)?;
        scale.amount_of(values[self.corner as usize].as_ref()?)
    }

    fn delay_entry(&mut self, instances: &[InstanceId], entry: &DelayEntry) {
        let position = entry.position;
        match &entry.kind {
            DelayKind::PathPulse(pulse) => self.path_pulse(instances, pulse, false, position),
            DelayKind::PathPulsePercent(pulse) => self.path_pulse(instances, pulse, true, position),
            DelayKind::Define { mode, delay } => match delay {
                DelayDef::Iopath {
                    condition,
                    input,
                    output,
                    ignored_retain: _,
                    values,
                } => self.iopath(instances, *mode, condition, input, output, values, position),
                DelayDef::Port { port, values } => {
                    self.interconnect(instances, *mode, None, port, values, position, OnPort::Port)
                }
                DelayDef::Interconnect {
                    source,
                    load,
                    values,
                } => self.interconnect(
                    instances,
                    *mode,
                    Some(source),
                    load,
                    values,
                    position,
                    OnPort::Interconnect,
                ),
                DelayDef::NetDelay { net, values } => self.interconnect(
                    instances,
                    *mode,
                    None,
                    net,
                    values,
                    position,
                    OnPort::NetDelay,
                ),
                DelayDef::Device { port, values } => {
                    self.device(instances, *mode, port.as_ref(), values, position)
                }
            },
        }
    }

    /// `PATHPULSE` and `PATHPULSEPERCENT` (SDF 3.0 §3-12, §3-14): the
    /// limits of every path of the instance, or of those between the two
    /// ports it names.
    fn path_pulse(
        &mut self,
        instances: &[InstanceId],
        pulse: &PathPulse,
        percent: bool,
        position: Position,
    ) {
        let reject = self.chosen(pulse.reject);
        let error = pulse
            .error
            .map(|value| self.chosen(value))
            .unwrap_or(reject);
        let keyword = if percent {
            "PATHPULSEPERCENT"
        } else {
            "PATHPULSE"
        };
        // An empty slot keeps the limit it stands for (SDF 3.0 §3-17).
        if reject.is_none() && error.is_none() {
            return self.warn(position, format!("{keyword} gives no limit"));
        }
        let mut found = false;
        for instance in instances {
            for id in self.design.paths_of(*instance) {
                let arcs = self.path_pair_arcs(id, &pulse.path);
                if matches!(arcs, Arcs::None) {
                    continue;
                }
                found = true;
                // The later of a `PATHPULSE` and a `PATHPULSEPERCENT` wins.
                self.paths[id.index()].update(&arcs, |timing| {
                    for (limit, limits, percents) in [
                        (reject, &mut timing.reject, &mut timing.reject_percent),
                        (error, &mut timing.error, &mut timing.error_percent),
                    ] {
                        if let Some(limit) = limit {
                            *limits = [(!percent).then_some(limit); 12];
                            *percents = [percent.then_some(limit); 12];
                        }
                    }
                });
            }
        }
        self.count_or_warn(found, position, keyword, |counts| {
            if percent {
                counts.path_pulse_percent += 1;
            } else {
                counts.path_pulse += 1;
            }
        });
    }

    /// The arcs of a path a `PATHPULSE` names: those between its two ports,
    /// or all of them.
    fn path_pair_arcs(&self, id: PathId, pair: &Option<(Path, Path)>) -> Arcs {
        let Some((input, output)) = pair else {
            return Arcs::All;
        };
        let path = self.design.path(id);
        let (Ok(input), Ok(output)) = (
            self.resolve_port(path.instance, input),
            self.resolve_port(path.instance, output),
        ) else {
            return Arcs::None;
        };
        self.arcs(path, Some(input), Some(output))
    }

    #[allow(clippy::too_many_arguments)]
    fn iopath(
        &mut self,
        instances: &[InstanceId],
        mode: DelayMode,
        condition: &PathCondition,
        input: &PortSpec,
        output: &Path,
        values: &[DelayValue],
        position: Position,
    ) {
        let mut found = false;
        for instance in instances {
            let (Ok(from), Ok(to)) = (
                self.resolve_port(*instance, &input.port),
                self.resolve_port(*instance, output),
            ) else {
                continue;
            };
            for id in self.design.paths_of(*instance) {
                let path = self.design.path(id);
                let arcs = self.arcs(path, Some(from), Some(to));
                if matches!(arcs, Arcs::None)
                    || !self.condition_matches(path, condition)
                    || !self.edge_matches(path, input.edge)
                {
                    continue;
                }
                found = true;
                self.apply_path(id, &arcs, mode, values);
                self.on_port(to, OnPort::Iopath, position);
            }
        }
        if !found {
            let condition = match condition {
                PathCondition::None => String::new(),
                PathCondition::CondElse => " under CONDELSE".to_owned(),
                PathCondition::Cond(condition) => format!(" under COND {}", condition.text),
            };
            return self.warn(
                position,
                self.unmatched(instances, input, output, &format!("IOPATH{condition}")),
            );
        }
        self.counts.iopath += 1;
    }

    /// Why an entry that names two ports matched nothing: the first port
    /// that is missing, or else that no path joins them. `first` is written
    /// with its edge, `negedge clk`.
    fn unmatched(
        &self,
        instances: &[InstanceId],
        first: &PortSpec,
        second: &Path,
        keyword: &str,
    ) -> String {
        let missing = |path: &Path| {
            instances.iter().find_map(|instance| {
                self.resolve_port_or_net(*instance, path, true)
                    .err()
                    .map(|reason| format!("{keyword}: {reason}"))
            })
        };
        missing(&first.port)
            .or_else(|| missing(second))
            .unwrap_or_else(|| {
                format!(
                    "{keyword} {} -> {} matched no module path of {}",
                    port_text(first),
                    path_text(second),
                    instances
                        .iter()
                        .map(|instance| self.design.instance_path(*instance))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }

    /// The arcs of a module path from a bit of the input to a bit of the
    /// output, the corresponding bit where the path is parallel (SDF 3.0
    /// §3-19; IEEE 1364-2001 §14.2.5). `None` for a port is every bit.
    fn arcs(&self, path: &ModulePath, input: Option<PortRef>, output: Option<PortRef>) -> Arcs {
        // The bits of the terminals, each with whether the port names it.
        let bits = |terms: &[ExprId], wanted: Option<PortRef>| {
            let wanted = wanted.map(|port| (port.object, port.bits(self.design)));
            let mut bits = Vec::new();
            for term in terms {
                let Some(object) = self.root_object(*term) else {
                    continue;
                };
                let (low, width) = self
                    .design
                    .specify_facts()
                    .terminals
                    .get(term)
                    .copied()
                    .unwrap_or_else(|| {
                        let ty = self.design.object(object).ty;
                        (0, self.design.r#type(ty).width().unwrap_or(1))
                    });
                for bit in low..low + width {
                    let named = wanted.is_none_or(|(found, (from, size))| {
                        found == object && from <= bit && bit < from + size
                    });
                    bits.push(((object, bit), named));
                }
            }
            bits
        };
        let sources = bits(&path.sources, input);
        let destinations = bits(&path.destinations, output);
        let (selected, all): (Vec<_>, bool) = match path.connection {
            PathConnection::Parallel => {
                let selected: Vec<_> = sources
                    .iter()
                    .zip(&destinations)
                    .filter(|(source, destination)| source.1 && destination.1)
                    .map(|(source, destination)| (source.0, destination.0))
                    .collect();
                let all = selected.len() == sources.len().max(destinations.len());
                (selected, all)
            }
            PathConnection::Full => {
                let all = sources.iter().chain(&destinations).all(|bit| bit.1);
                let selected = sources
                    .iter()
                    .filter(|source| source.1)
                    .flat_map(|source| {
                        destinations
                            .iter()
                            .filter(|destination| destination.1)
                            .map(|destination| (source.0, destination.0))
                    })
                    .collect();
                (selected, all)
            }
        };
        if selected.is_empty() {
            Arcs::None
        } else if all {
            Arcs::All
        } else {
            Arcs::Only(selected)
        }
    }

    /// The condition of an `IOPATH` against that of a module path (SDF 3.0
    /// §3-19, §3-20): none matches every path between the ports, a `COND`
    /// the `if` paths of the same expression and a `CONDELSE` the `ifnone`
    /// path.
    fn condition_matches(&self, path: &ModulePath, condition: &PathCondition) -> bool {
        match (condition, &path.condition) {
            (PathCondition::None, _) => true,
            (PathCondition::CondElse, DesignCondition::Ifnone) => true,
            (PathCondition::Cond(sdf), DesignCondition::If(expr)) => {
                same_condition(&sdf.text, self.condition_text(*expr))
            }
            _ => false,
        }
    }

    /// The edge of an `IOPATH` against the edge of a module path (SDF 3.0
    /// §3-19, §3-28): an entry without an edge matches any path between the
    /// ports; one with an edge matches an edge-sensitive path of that edge,
    /// or an edge-sensitive path that names no edge, and no simple path.
    fn edge_matches(&self, path: &ModulePath, edge: Option<Edge>) -> bool {
        let Some(edge) = edge else {
            return true;
        };
        match (path.is_edge_sensitive(), path.edge) {
            (true, None) => true,
            (true, Some(found)) => edge.covers(found),
            (false, _) => false,
        }
    }

    fn apply_path(&mut self, id: PathId, arcs: &Arcs, mode: DelayMode, values: &[DelayValue]) {
        let slots = expand_sdf(values, |value| self.chosen(value));
        self.paths[id.index()].update(arcs, |timing| timing.apply(mode, &slots));
    }

    /// A `DEVICE`: every module path of the instance, or every one that
    /// ends at the port it names (SDF 3.0 §3-23).
    fn device(
        &mut self,
        instances: &[InstanceId],
        mode: DelayMode,
        port: Option<&Path>,
        values: &[DelayValue],
        position: Position,
    ) {
        let mut found = false;
        let mut reason = None;
        for instance in instances {
            let output = match port.map(|port| self.resolve_port(*instance, port)) {
                Some(Err(why)) => {
                    reason.get_or_insert(format!("DEVICE: {why}"));
                    continue;
                }
                Some(Ok(output)) => Some(output),
                None => None,
            };
            let mut any = false;
            for id in self.design.paths_of(*instance) {
                let path = self.design.path(id);
                let arcs = self.arcs(path, None, output);
                if matches!(arcs, Arcs::None) {
                    continue;
                }
                any = true;
                self.apply_path(id, &arcs, mode, values);
                let output = output.or_else(|| {
                    path.destinations
                        .first()
                        .and_then(|destination| self.root_object(*destination))
                        .map(|object| PortRef {
                            instance: *instance,
                            object,
                            select: None,
                        })
                });
                if let Some(output) = output {
                    self.on_port(output, OnPort::Device, position);
                }
            }
            found |= any;
            if !any {
                let what = match output {
                    Some(output) => format!(
                        "no module path of {} ends at {}",
                        self.design.instance_path(*instance),
                        self.design.object(output.object).name
                    ),
                    None => format!(
                        "{} has no module path",
                        self.design.instance_path(*instance)
                    ),
                };
                reason.get_or_insert(format!("DEVICE: {what}"));
            }
        }
        if found {
            self.counts.device += 1;
        } else {
            self.warn(
                position,
                reason.unwrap_or_else(|| "DEVICE matched no module path".to_owned()),
            );
        }
    }

    /// A `PORT`, `INTERCONNECT` or `NETDELAY` entry (SDF 3.0 §3-22, §3-23).
    #[allow(clippy::too_many_arguments)]
    fn interconnect(
        &mut self,
        instances: &[InstanceId],
        mode: DelayMode,
        source: Option<&Path>,
        load: &Path,
        values: &[DelayValue],
        position: Position,
        kind: OnPort,
    ) {
        let keyword = kind.keyword();
        let port_only = kind != OnPort::NetDelay;
        let mut found = false;
        let mut reason = None;
        for instance in instances {
            let load = match self.resolve_port_or_net(*instance, load, port_only) {
                Ok(load) => load,
                Err(why) => {
                    reason.get_or_insert(format!("{keyword}: {why}"));
                    continue;
                }
            };
            let source = match source {
                Some(source) => match self.resolve_port(*instance, source) {
                    Ok(source) => Some(source),
                    Err(why) => {
                        reason.get_or_insert(format!("{keyword}: {why}"));
                        continue;
                    }
                },
                None => None,
            };
            let direction = |port: PortRef| self.design.object(port.object).port;
            if let Some(source) = source {
                // The source is an output or a bidirectional port, or an
                // input port of the cell itself, which is driven from above
                // (SDF 3.0 §3-22).
                let output = matches!(
                    direction(source),
                    Some(Direction::Output | Direction::Inout)
                ) || (direction(source) == Some(Direction::Input)
                    && source.instance == *instance);
                if !output {
                    reason.get_or_insert(format!(
                        "{keyword}: {} is not an output port",
                        self.port_text(source)
                    ));
                    continue;
                }
            }
            let object = self.design.object(load.object);
            if !port_only && object.port.is_none() && !matches!(object.kind, ObjKind::Net(_)) {
                reason.get_or_insert(format!("{keyword}: {} is not a net", self.port_text(load)));
                continue;
            }
            if port_only && !matches!(direction(load), Some(Direction::Input | Direction::Inout)) {
                reason.get_or_insert(format!(
                    "{keyword}: {} is not an input port",
                    self.port_text(load)
                ));
                continue;
            }
            if let Some(source) = source {
                let design = self.design;
                let nets = self.nets.get_or_insert_with(|| Nets::of(design));
                if !nets.joins(design, source, load) {
                    reason.get_or_insert(format!(
                        "{keyword}: no net joins {} and {}",
                        self.port_text(source),
                        self.port_text(load)
                    ));
                    continue;
                }
            }
            found = true;
            let index = self
                .interconnects
                .iter()
                .position(|found| found.source == source && found.load == load)
                .unwrap_or_else(|| {
                    self.interconnects.push(Interconnect {
                        source,
                        load,
                        // A wire delays nothing until a file says so.
                        timing: Timing::of([Some(0); 12]),
                    });
                    self.interconnects.len() - 1
                });
            let slots = expand_sdf(values, |value| self.chosen(value));
            self.interconnects[index].timing.apply(mode, &slots);
            self.on_port(load, kind, position);
        }
        if !found {
            return self.warn(
                position,
                reason.unwrap_or_else(|| format!("{keyword} matched no port")),
            );
        }
        match kind {
            OnPort::Interconnect => self.counts.interconnect += 1,
            OnPort::Port => self.counts.port += 1,
            OnPort::NetDelay => self.counts.net_delay += 1,
            _ => {}
        }
    }

    /// Records that a kind of entry annotated a port, and reports the kinds
    /// the specification keeps apart when both reach one port (SDF 3.0
    /// §3-23): once per port.
    fn on_port(&mut self, port: PortRef, kind: OnPort, position: Position) {
        if let Some((other, pair)) = kind.conflict() {
            if self.on_ports.iter().any(|(found, found_kind, _)| {
                found.overlaps(self.design, port) && *found_kind == other
            }) {
                self.warn(
                    position,
                    format!("{pair} both annotate {}", self.port_text(port)),
                );
                let design = self.design;
                self.on_ports
                    .retain(|(found, _, _)| !found.overlaps(design, port));
                return;
            }
        }
        self.on_ports.push((port, kind, position));
    }

    /// The specparam a `LABEL` entry names (IEEE 1364-2001 §16.2.3).
    fn label_entry(&mut self, instances: &[InstanceId], label: &Label) {
        let mut found = false;
        let mut reason = None;
        for instance in instances {
            let object = self
                .design
                .objects_of(*instance)
                .iter()
                .copied()
                .find(|object| {
                    let found = self.design.object(*object);
                    same_name(&found.name, &label.name)
                        && matches!(found.kind, ObjKind::Specparam { .. })
                });
            let Some(object) = object else {
                reason.get_or_insert(format!(
                    "LABEL: no specparam named {} in {}",
                    label.name,
                    self.design.instance_path(*instance)
                ));
                continue;
            };
            if label.values.len() != 1 {
                reason.get_or_insert(format!(
                    "LABEL: {} gives {} values, not one",
                    label.name,
                    label.values.len()
                ));
                continue;
            }
            let value = match &label.values[0] {
                DelayValue::Delay(value) => *value,
                DelayValue::Pulse(value, _) | DelayValue::RejectError(value, _, _) => *value,
            };
            let Some(value) = self.chosen(value) else {
                // A null value changes nothing (SDF 3.0 §3-18).
                found = true;
                continue;
            };
            let scale = Scale::of(self.design, *instance);
            let annotated = match label.mode {
                DelayMode::Absolute => Some((scale.units(value), value)),
                DelayMode::Increment => self
                    .specparam_value(object, scale)
                    .and_then(|old| scale.increment(old, value)),
            };
            let value = annotated.map(|(_, fs)| fs);
            let amount = annotated.map(|(units, _)| units);
            let Some(fits) = self.reevaluation.annotate(object, amount) else {
                self.warn(
                    label.position,
                    format!(
                        "LABEL: missing declaration for specparam {} in {}",
                        label.name,
                        self.design.instance_path(*instance)
                    ),
                );
                continue;
            };
            if !fits {
                self.warn(
                    label.position,
                    format!(
                        "LABEL: the value of {} in {} does not fit its width and is truncated",
                        label.name,
                        self.design.instance_path(*instance)
                    ),
                );
            }
            if value.is_none() {
                self.warn(
                    label.position,
                    format!(
                        "LABEL: increment of {} in {} has no value",
                        label.name,
                        self.design.instance_path(*instance)
                    ),
                );
            }
            match self.labels.iter_mut().find(|entry| entry.object == object) {
                Some(entry) => entry.value = value,
                None => self.labels.push(LabelValue {
                    object,
                    value,
                    position: label.position,
                }),
            }
            found = true;
        }
        if found {
            self.counts.label += 1;
        } else {
            self.warn(
                label.position,
                reason.unwrap_or_else(|| "LABEL matched no specparam".to_owned()),
            );
        }
    }

    /// One timing check entry against the checks of the instances (SDF 3.0
    /// §3-26 to §3-35; IEEE 1364-2001 §16.2.2).
    fn check_entry(&mut self, instances: &[InstanceId], entry: &TimingCheck) {
        let shape = Shape::of(&entry.kind);
        let keyword = shape.keyword;
        let limits: Vec<Option<Femtoseconds>> = shape
            .limits
            .iter()
            .map(|value| self.chosen(**value))
            .collect();
        if let Some(pair) = shape.pair {
            // Either limit of a `SETUPHOLD` or a `RECREM` may be negative,
            // but their sum must be positive (SDF 3.0 §3-30, §3-33).
            if let (Some(a), Some(b)) = (limits[pair], limits[pair + 1]) {
                if a + b <= 0 {
                    self.warn(
                        entry.position,
                        format!("{keyword}: the sum of its two limits is not positive"),
                    );
                }
            }
        }
        if shape.control_edge && !entry_control_has_edge(&entry.kind) {
            // The control port of a `NOCHANGE` carries an edge (SDF 3.0
            // §3-35).
            return self.warn(
                entry.position,
                format!("{keyword} requires an edge on its control port"),
            );
        }
        let mut found = false;
        let mut reason = None;
        // The checks that kept their limit because a value is negative and
        // they take no negative one.
        let mut kept: Vec<&'static str> = Vec::new();
        for instance in instances {
            for id in self.design.timing_checks_of(*instance) {
                let check = self.design.timing_check(id);
                let Some(slots) = shape.slots_for(check.kind) else {
                    continue;
                };
                if let Err(why) = self.check_matches(*instance, check, &shape) {
                    reason.get_or_insert(format!("{keyword}: {why}"));
                    continue;
                }
                found = true;
                let timing = &mut self.checks[id.index()];
                for &(value, slot) in slots {
                    let Some(limit) = limits[value] else {
                        continue;
                    };
                    if limit < 0 && is_separate(check.kind) {
                        if !kept.contains(&check.kind.name()) {
                            kept.push(check.kind.name());
                        }
                        continue;
                    }
                    timing.limits[slot] = Some(limit);
                }
            }
        }
        if !found {
            return self.warn(
                entry.position,
                reason.unwrap_or_else(|| format!("{keyword} matched no timing check")),
            );
        }
        match kept.as_slice() {
            [] => {}
            [one] => self.warn(
                entry.position,
                format!("{keyword}: {one} takes no negative limit; its limit is left unchanged"),
            ),
            _ => self.warn(
                entry.position,
                format!(
                    "{keyword}: {} take no negative limit; their limits are left unchanged",
                    kept.join(" and ")
                ),
            ),
        }
        match keyword {
            "SETUP" => self.counts.setup += 1,
            "HOLD" => self.counts.hold += 1,
            "SETUPHOLD" => self.counts.setup_hold += 1,
            "RECOVERY" => self.counts.recovery += 1,
            "REMOVAL" => self.counts.removal += 1,
            "RECREM" => self.counts.recrem += 1,
            "SKEW" => self.counts.skew += 1,
            "WIDTH" => self.counts.width += 1,
            "PERIOD" => self.counts.period += 1,
            "NOCHANGE" => self.counts.no_change += 1,
            _ => {}
        }
    }

    /// Whether a check is one the entry annotates: each of its ports against
    /// the check event of its role.
    fn check_matches(
        &self,
        instance: InstanceId,
        check: &crate::design::TimingCheck,
        shape: &Shape,
    ) -> Result<(), String> {
        // `SCOND` and `CCOND` are the timestamp and the timecheck condition
        // of the check, and take precedence over a `COND` on a port (SDF 3.0
        // §3-27).
        let qualified = shape.stamp.is_some() || shape.check.is_some();
        for (sdf, found, role) in [
            (shape.stamp, check.timestamp_condition, "timestamp"),
            (shape.check, check.timecheck_condition, "timecheck"),
        ] {
            if let Some(sdf) = sdf {
                self.condition_is(sdf, found, role)?;
            }
        }
        self.event_matches(
            instance,
            &check.reference,
            shape.reference,
            qualified,
            "reference",
        )?;
        if let (Some(data), Some(event)) = (shape.data, check.data.as_ref()) {
            self.event_matches(instance, event, data, qualified, "data")?;
        }
        Ok(())
    }

    /// An SDF port against a timing check event: the port object, the edge
    /// and the condition (SDF 3.0 §3-27, §3-28).
    fn event_matches(
        &self,
        instance: InstanceId,
        event: &TimingCheckEvent,
        port: &CheckPort,
        qualified: bool,
        role: &str,
    ) -> Result<(), String> {
        let resolved = self
            .resolve_port(instance, &port.port.port)
            .map_err(|why| format!("{role} port: {why}"))?;
        if !self.names(event.signal, resolved) {
            return Err(format!(
                "{role} port {} is not the check's",
                path_text(&port.port.port)
            ));
        }
        if let Some(edge) = port.port.edge {
            match &event.edge {
                Some(found) if edge_covers(edge, found) => {}
                Some(found) => {
                    return Err(format!(
                        "{role} port edge {} is not the check's {}",
                        edge.keyword(),
                        found.keyword()
                    ))
                }
                None => return Err(format!("{role} port has an edge and the check none")),
            }
        }
        match &port.condition {
            Some(sdf) if !qualified => {
                self.condition_is(sdf, event.condition, &format!("{role} port"))
            }
            _ => Ok(()),
        }
    }

    /// Whether a condition of an entry is the one of the check.
    fn condition_is(
        &self,
        sdf: &Condition,
        found: Option<ExprId>,
        role: &str,
    ) -> Result<(), String> {
        let Some(expr) = found else {
            return Err(format!(
                "{role} has condition `{}` and the check none",
                sdf.text
            ));
        };
        let written = self.condition_text(expr);
        if same_condition(&sdf.text, written) {
            Ok(())
        } else {
            Err(format!(
                "{role} condition `{}` is not the check's `{written}`",
                sdf.text
            ))
        }
    }

    fn condition_text(&self, expr: ExprId) -> &str {
        self.design
            .specify_facts()
            .conditions
            .get(&expr)
            .map_or("", |text| text)
    }

    /// Whether a terminal of the design names a bit of the port.
    fn names(&self, term: ExprId, port: PortRef) -> bool {
        if self.root_object(term) != Some(port.object) {
            return false;
        }
        match self.design.specify_facts().terminals.get(&term) {
            Some(&(low, width)) => {
                let (from, size) = port.bits(self.design);
                low < from + size && from < low + width
            }
            None => true,
        }
    }

    /// The member of a triple at the corner; a null value gives none.
    fn chosen(&self, value: Value) -> Option<Femtoseconds> {
        match value {
            Value::Empty => None,
            Value::Single(value) => Some(value),
            Value::Triple(members) => members[self.corner as usize],
        }
    }

    fn count_or_warn(
        &mut self,
        found: bool,
        position: Position,
        keyword: &str,
        count: impl FnOnce(&mut Counts),
    ) {
        if found {
            count(&mut self.counts);
        } else {
            self.warn(position, format!("{keyword} matched no module path"));
        }
    }

    fn resolve_port(&self, instance: InstanceId, path: &Path) -> Result<PortRef, String> {
        self.resolve_port_or_net(instance, path, true)
    }

    /// The port a path names: the instances it walks and the port, or the
    /// net, it ends with (SDF 3.0 §4-2 `port_instance`).
    fn resolve_port_or_net(
        &self,
        instance: InstanceId,
        path: &Path,
        port_only: bool,
    ) -> Result<PortRef, String> {
        let (last, parents) = path.0.split_last().ok_or("names no port")?;
        let (holder, scope) = resolve(self.design, instance, &Path(parents.to_vec()))?;
        let scope = scope.ok_or("names a port of a primitive")?;
        let own = self.design.instance(holder).scope == Some(scope);
        let name = last.name.clone();
        let object = self
            .design
            .scope(scope)
            .objects
            .iter()
            .copied()
            .find(|object| {
                let found = self.design.object(*object);
                same_name(&found.name, &name) && (!port_only || found.port.is_some())
            })
            .or_else(|| {
                // A port the header binds to an object of another name,
                // `.EXT(sig)`.
                let def = self.design.def(self.design.instance(holder).def);
                def.ports
                    .iter()
                    .filter(|_| own)
                    .find(|port| !port.name.is_empty() && same_name(&port.name, &name))
                    .and_then(|port| {
                        port.objects()
                            .find_map(|name| self.design.lookup(scope, name))
                    })
            });
        let Some(object) = object else {
            return Err(format!(
                "`{}` is not {} of {}",
                name,
                if port_only {
                    "a port"
                } else {
                    "a net or a port"
                },
                self.design.instance_path(holder)
            ));
        };
        let select = match last.select {
            None => None,
            Some(select) => {
                let (left, right) = match select {
                    SdfSelect::Bit(bit) => (bit, bit),
                    SdfSelect::Range(left, right) => (left, right),
                };
                let found = self.design.object(object);
                let range = self.design.r#type(found.ty).select_range();
                let indices = i64::try_from(left).ok().zip(i64::try_from(right).ok());
                let indices = indices.filter(|(left, right)| {
                    range.is_some_and(|range| {
                        range.range().contains(left) && range.range().contains(right)
                    })
                });
                Some(indices.ok_or_else(|| {
                    format!(
                        "`{}` selects no bit of {}",
                        segment_name(last),
                        self.design.instance_path(holder)
                    )
                })?)
            }
        };
        Ok(PortRef {
            instance: holder,
            object,
            select,
        })
    }

    /// The object a path terminal or a check event names, below its selects.
    fn root_object(&self, expr: ExprId) -> Option<ObjectId> {
        let mut current = expr;
        loop {
            match &self.design.expr(current).kind {
                ExprKind::Ref(object) => return Some(*object),
                ExprKind::Select { base, .. } => current = *base,
                _ => return None,
            }
        }
    }

    fn port_text(&self, port: PortRef) -> String {
        let select = match port.select {
            None => String::new(),
            Some((left, right)) if left == right => format!("[{left}]"),
            Some((left, right)) => format!("[{left}:{right}]"),
        };
        format!(
            "{}{select} of {}",
            self.design.object(port.object).name,
            self.design.instance_path(port.instance)
        )
    }

    /// Single numbers and triples are not mixed in one file (SDF 3.0
    /// §3-18): one warning, at the first value of the later kind.
    fn check_mixing(&mut self, file: &SdfFile) {
        let mut values: Vec<(Value, Position)> = Vec::new();
        for cell in &file.cells {
            for entry in &cell.delays {
                match &entry.kind {
                    DelayKind::PathPulse(pulse) | DelayKind::PathPulsePercent(pulse) => {
                        values.push((pulse.reject, entry.position));
                        if let Some(error) = pulse.error {
                            values.push((error, entry.position));
                        }
                    }
                    DelayKind::Define { delay, .. } => {
                        values.extend(defined_values(delay, entry.position))
                    }
                }
            }
            for check in &cell.checks {
                values.extend(check_values(&check.kind, check.position));
            }
            for label in &cell.labels {
                for value in &label.values {
                    values.extend(delval_values(value, label.position));
                }
            }
        }
        let mut seen: Option<(bool, Position)> = None;
        for (value, position) in values {
            if value == Value::Empty {
                continue;
            }
            let triple = matches!(value, Value::Triple(_));
            match seen {
                None => seen = Some((triple, position)),
                Some((first, _)) if first != triple => {
                    self.warn(
                        position,
                        "the file mixes single values with min:typ:max triples".to_owned(),
                    );
                    return;
                }
                _ => {}
            }
        }
    }
}

/// Whether a check is one a `SETUPHOLD` or a `RECREM` gives one value of
/// its two, which takes no negative limit (IEEE 1800 §31.9).
fn is_separate(kind: TimingCheckKind) -> bool {
    matches!(
        kind,
        TimingCheckKind::Setup
            | TimingCheckKind::Hold
            | TimingCheckKind::Recovery
            | TimingCheckKind::Removal
    )
}

/// Which Verilog checks an entry annotates and which of its values gives
/// which of their limits (IEEE 1364-2001 §16.2.2, Table 63).
struct Shape<'e> {
    keyword: &'static str,
    /// The Verilog checks with the limits the entry gives, each as the index
    /// of the value among the entry's and of the limit among the check's.
    targets: Vec<(TimingCheckKind, &'static [(usize, usize)])>,
    /// The port against the reference event, the clock of a setup check.
    reference: &'e CheckPort,
    /// The port against the data event; `None` for `$width` and `$period`.
    data: Option<&'e CheckPort>,
    /// `SCOND` and `CCOND` of a `SETUPHOLD` or a `RECREM`, against the
    /// timestamp and the timecheck condition of the Verilog check.
    stamp: Option<&'e Condition>,
    check: Option<&'e Condition>,
    limits: Vec<&'e Value>,
    /// The index of the first of two limits whose sum must be positive.
    pair: Option<usize>,
    /// The reference port must carry an edge.
    control_edge: bool,
}

/// What the arms of [`Shape::of`] agree on: the keyword, the Verilog checks
/// with their limit slots, the ports against the reference and the data
/// events, and the limit values.
type ShapeParts<'e> = (
    &'static str,
    Vec<(TimingCheckKind, &'static [(usize, usize)])>,
    &'e CheckPort,
    Option<&'e CheckPort>,
    Vec<&'e Value>,
);

impl<'e> Shape<'e> {
    fn of(kind: &'e CheckKind) -> Shape<'e> {
        use TimingCheckKind::*;
        // Which SDF port stands against which event of the Verilog check
        // (IEEE 1364-2001 Table 63): the reference event of `$setup` and
        // `$hold` is the clock, and that of `$recovery`, `$removal` and
        // `$recrem` the control signal, which SDF writes first.
        let (keyword, targets, reference, data, limits): ShapeParts<'e> = match kind {
            CheckKind::Setup {
                data,
                reference,
                limit,
            } => (
                "SETUP",
                vec![(Setup, &[(0, 0)]), (SetupHold, &[(0, 0)])],
                reference,
                Some(data),
                vec![limit],
            ),
            CheckKind::Hold {
                data,
                reference,
                limit,
            } => (
                "HOLD",
                vec![(Hold, &[(0, 0)]), (SetupHold, &[(0, 1)])],
                reference,
                Some(data),
                vec![limit],
            ),
            CheckKind::Recovery {
                control,
                reference,
                limit,
            } => (
                "RECOVERY",
                vec![(Recovery, &[(0, 0)]), (RecRem, &[(0, 0)])],
                control,
                Some(reference),
                vec![limit],
            ),
            CheckKind::Removal {
                control,
                reference,
                limit,
            } => (
                "REMOVAL",
                vec![(Removal, &[(0, 0)]), (RecRem, &[(0, 1)])],
                control,
                Some(reference),
                vec![limit],
            ),
            CheckKind::Skew {
                stamp,
                check,
                limit,
            } => (
                "SKEW",
                vec![(Skew, &[(0, 0)])],
                stamp,
                Some(check),
                vec![limit],
            ),
            CheckKind::Width { port, limit } => {
                ("WIDTH", vec![(Width, &[(0, 0)])], port, None, vec![limit])
            }
            CheckKind::Period { port, limit } => {
                ("PERIOD", vec![(Period, &[(0, 0)])], port, None, vec![limit])
            }
            CheckKind::NoChange {
                control,
                data,
                setup,
                hold,
            } => {
                return Shape {
                    keyword: "NOCHANGE",
                    targets: vec![(NoChange, &[(0, 0), (1, 1)])],
                    reference: control,
                    data: Some(data),
                    stamp: None,
                    check: None,
                    limits: vec![setup, hold],
                    pair: None,
                    control_edge: true,
                }
            }
            CheckKind::SetupHold {
                data,
                reference,
                setup,
                hold,
                stamp,
                check,
            } => {
                return Shape {
                    keyword: "SETUPHOLD",
                    targets: vec![
                        (Setup, &[(0, 0)]),
                        (Hold, &[(1, 0)]),
                        (SetupHold, &[(0, 0), (1, 1)]),
                    ],
                    reference,
                    data: Some(data),
                    stamp: stamp.as_ref(),
                    check: check.as_ref(),
                    limits: vec![setup, hold],
                    pair: Some(0),
                    control_edge: false,
                }
            }
            CheckKind::Recrem {
                control,
                reference,
                recovery,
                removal,
                stamp,
                check,
            } => {
                return Shape {
                    keyword: "RECREM",
                    targets: vec![
                        (Recovery, &[(0, 0)]),
                        (Removal, &[(1, 0)]),
                        (RecRem, &[(0, 0), (1, 1)]),
                    ],
                    reference: control,
                    data: Some(reference),
                    stamp: stamp.as_ref(),
                    check: check.as_ref(),
                    limits: vec![recovery, removal],
                    pair: Some(0),
                    control_edge: false,
                }
            }
        };
        Shape {
            keyword,
            targets,
            reference,
            data,
            stamp: None,
            check: None,
            limits,
            pair: None,
            control_edge: false,
        }
    }

    fn slots_for(&self, kind: TimingCheckKind) -> Option<&'static [(usize, usize)]> {
        self.targets
            .iter()
            .find(|(found, _)| *found == kind)
            .map(|(_, slots)| *slots)
    }
}

fn entry_control_has_edge(kind: &CheckKind) -> bool {
    match kind {
        CheckKind::NoChange { control, .. } => control.port.edge.is_some(),
        _ => true,
    }
}

/// Whether the SDF edge identifier is the edge a check event names (SDF 3.0
/// §3-28): `posedge` and `negedge` are the keywords, or `edge` alone; each
/// of the six transition identifiers is a list of that one transition.
fn edge_covers(sdf: Edge, model: &TimingCheckEdge) -> bool {
    use crate::design::Edge as Keyword;
    match (sdf, model) {
        (Edge::Posedge, TimingCheckEdge::Edge(Keyword::Posedge | Keyword::Both)) => true,
        (Edge::Negedge, TimingCheckEdge::Edge(Keyword::Negedge | Keyword::Both)) => true,
        // A list is a `posedge` or a `negedge` when each of its transitions
        // is one (IEEE 1364-2001 §15.4).
        (Edge::Posedge | Edge::Negedge, TimingCheckEdge::Transitions(list)) => {
            !list.is_empty()
                && list.iter().all(|found| {
                    let rises = found.from == Bit::Zero || found.to == Bit::One;
                    let falls = found.from == Bit::One || found.to == Bit::Zero;
                    if sdf == Edge::Posedge {
                        rises && !falls
                    } else {
                        falls && !rises
                    }
                })
        }
        (sdf, TimingCheckEdge::Transitions(list)) => {
            list.len() == 1 && list[0] == transition_of(sdf)
        }
        _ => false,
    }
}

/// The transition an SDF edge identifier names.
fn transition_of(sdf: Edge) -> crate::design::EdgeTransition {
    let (from, to) = match sdf {
        Edge::ZeroOne => (Bit::Zero, Bit::One),
        Edge::OneZero => (Bit::One, Bit::Zero),
        Edge::ZeroZ => (Bit::Zero, Bit::Z),
        Edge::ZOne => (Bit::Z, Bit::One),
        Edge::OneZ => (Bit::One, Bit::Z),
        Edge::ZZero => (Bit::Z, Bit::Zero),
        Edge::Posedge | Edge::Negedge => (Bit::Zero, Bit::One),
    };
    crate::design::EdgeTransition { from, to }
}

impl Edge {
    /// Whether the SDF edge identifier is the edge a module path names: a
    /// `posedge` is `01`, `0z` or `z1`, a `negedge` is `10`, `1z` or `z0`
    /// (IEEE 1364-2005 §9.7.3).
    fn covers(self, edge: crate::design::Edge) -> bool {
        use crate::design::Edge as Keyword;
        match self {
            Edge::Posedge | Edge::ZeroOne | Edge::ZeroZ | Edge::ZOne => {
                matches!(edge, Keyword::Posedge | Keyword::Both)
            }
            Edge::Negedge | Edge::OneZero | Edge::OneZ | Edge::ZZero => {
                matches!(edge, Keyword::Negedge | Keyword::Both)
            }
        }
    }

    fn keyword(self) -> &'static str {
        Edge::ALL
            .iter()
            .find(|(_, edge)| *edge == self)
            .map_or("edge", |(keyword, _)| *keyword)
    }
}

impl TimingCheckEdge {
    fn keyword(&self) -> String {
        match self {
            TimingCheckEdge::Edge(edge) => edge.keyword().to_owned(),
            TimingCheckEdge::Transitions(list) => {
                let listed: Vec<String> = list
                    .iter()
                    .map(|transition| format!("{}{}", transition.from, transition.to))
                    .collect();
                format!("edge [{}]", listed.join(", "))
            }
        }
    }
}

fn subtree(design: &Design, root: InstanceId) -> Vec<InstanceId> {
    let mut found = vec![root];
    let mut index = 0;
    while index < found.len() {
        found.extend_from_slice(design.children(found[index]));
        index += 1;
    }
    found
}

fn same_name(left: &str, right: &str) -> bool {
    identifier_key(left) == identifier_key(right)
}

/// Whether two conditions are spelled the same, white space apart (SDF 3.0
/// §3-20: an exact character-for-character match).
fn same_condition(left: &str, right: &str) -> bool {
    fn squeezed(text: &str) -> String {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    }
    squeezed(left) == squeezed(right)
}

/// A port with its edge, as SDF writes it: `negedge clk`.
fn port_text(port: &PortSpec) -> String {
    match port.edge {
        Some(edge) => format!("{} {}", edge.keyword(), path_text(&port.port)),
        None => path_text(&port.port),
    }
}

fn segment_name(segment: &Segment) -> String {
    let mut name = segment.name.clone();
    match segment.select {
        None => {}
        Some(SdfSelect::Bit(bit)) => name.push_str(&format!("[{bit}]")),
        Some(SdfSelect::Range(left, right)) => name.push_str(&format!("[{left}:{right}]")),
    }
    name
}

/// Finds the instance a hierarchical path names, starting at `root` (SDF 3.0
/// §3-10): a segment is a child instance, or a generate block between them.
fn resolve(
    design: &Design,
    root: InstanceId,
    path: &Path,
) -> Result<(InstanceId, Option<ScopeId>), String> {
    let mut current = root;
    let mut scope = design.instance(root).scope;
    for segment in &path.0 {
        let name = segment_name(segment);
        let child = scope.and_then(|scope| {
            design.children(current).iter().copied().find(|child| {
                let child = design.instance(*child);
                same_name(&child.name, &name)
                    && (child.parent_scope == Some(scope)
                        || design.named_parent(child.parent_scope) == Some(scope))
            })
        });
        if let Some(child) = child {
            current = child;
            scope = design.instance(child).scope;
            continue;
        }
        let block = scope.and_then(|scope| {
            design
                .scopes()
                .iter()
                .enumerate()
                .find(|(_, block)| block.parent == Some(scope) && same_name(&block.name, &name))
                .map(|(index, _)| ScopeId::from(index as u32))
        });
        match block {
            Some(block) => scope = Some(block),
            None => {
                return Err(format!(
                    "`{}` below {}",
                    path_text(path),
                    design.instance_path(root)
                ))
            }
        }
    }
    Ok((current, scope))
}

/// The instance a path names: one that ends at a generate block names none.
fn resolve_instance(design: &Design, root: InstanceId, path: &Path) -> Result<InstanceId, String> {
    let (instance, scope) = resolve(design, root, path)?;
    if design.instance(instance).scope == scope {
        Ok(instance)
    } else {
        Err(format!(
            "`{}` below {}",
            path_text(path),
            design.instance_path(root)
        ))
    }
}

fn path_text(path: &Path) -> String {
    path.0
        .iter()
        .map(segment_name)
        .collect::<Vec<_>>()
        .join(".")
}

fn defined_values(delay: &DelayDef, position: Position) -> Vec<(Value, Position)> {
    let values: Vec<&DelayValue> = match delay {
        DelayDef::Iopath { values, .. } => values.iter().collect(),
        DelayDef::Port { values, .. }
        | DelayDef::Interconnect { values, .. }
        | DelayDef::NetDelay { values, .. }
        | DelayDef::Device { values, .. } => values.iter().collect(),
    };
    values
        .into_iter()
        .flat_map(|value| delval_values(value, position))
        .collect()
}

fn delval_values(value: &DelayValue, position: Position) -> Vec<(Value, Position)> {
    match value {
        DelayValue::Delay(value) => vec![(*value, position)],
        DelayValue::Pulse(delay, limit) => vec![(*delay, position), (*limit, position)],
        DelayValue::RejectError(delay, reject, error) => {
            vec![(*delay, position), (*reject, position), (*error, position)]
        }
    }
}

fn check_values(kind: &CheckKind, position: Position) -> Vec<(Value, Position)> {
    let values: Vec<Value> = match kind {
        CheckKind::Setup { limit, .. }
        | CheckKind::Hold { limit, .. }
        | CheckKind::Recovery { limit, .. }
        | CheckKind::Removal { limit, .. }
        | CheckKind::Skew { limit, .. }
        | CheckKind::Width { limit, .. }
        | CheckKind::Period { limit, .. } => vec![*limit],
        CheckKind::SetupHold { setup, hold, .. }
        | CheckKind::Recrem {
            recovery: setup,
            removal: hold,
            ..
        }
        | CheckKind::NoChange { setup, hold, .. } => vec![*setup, *hold],
    };
    values.into_iter().map(|value| (value, position)).collect()
}

/// The sum of two values, or of one when the other is not known; a sum that
/// does not fit is not known either.
fn add(old: Option<Femtoseconds>, value: Option<Femtoseconds>) -> Option<Femtoseconds> {
    match (old, value) {
        (Some(old), Some(value)) => old.checked_add(value),
        (known, None) => known,
        (None, Some(_)) => None,
    }
}

fn add_limit(old: Option<Femtoseconds>, value: Femtoseconds) -> Option<Femtoseconds> {
    old.and_then(|old| old.checked_add(value))
        .map(|sum| sum.max(0))
}

fn min_opt(a: Option<Femtoseconds>, b: Option<Femtoseconds>) -> Option<Femtoseconds> {
    a.zip(b).map(|(a, b)| a.min(b))
}

fn max_opt(a: Option<Femtoseconds>, b: Option<Femtoseconds>) -> Option<Femtoseconds> {
    a.zip(b).map(|(a, b)| a.max(b))
}

/// The delays of a list of `delval`s over the twelve transitions, with the
/// pulse limits each value gives its transitions (SDF 3.0 §3-17, §3-18).
struct Slots {
    delay: Transitions,
    /// The rejection and the error limit a `delval` gives the transition.
    limits: [(Option<Femtoseconds>, Option<Femtoseconds>); 12],
}

fn expand_sdf(values: &[DelayValue], chosen: impl Fn(Value) -> Option<Femtoseconds>) -> Slots {
    let mut delays = Vec::new();
    let mut limits = Vec::new();
    for value in values {
        let (delay, reject, error) = match value {
            DelayValue::Delay(value) => (chosen(*value), None, None),
            DelayValue::Pulse(delay, limit) => {
                let limit = chosen(*limit);
                (chosen(*delay), limit, limit)
            }
            DelayValue::RejectError(delay, reject, error) => {
                (chosen(*delay), chosen(*reject), chosen(*error))
            }
        };
        delays.push(delay);
        limits.push((reject, error));
    }
    // Four or five values are six with the last left out, and seven to
    // eleven are twelve (SDF 3.0 §3-18).
    match delays.len() {
        4 | 5 => {
            delays.resize(6, None);
            limits.resize(6, (None, None));
        }
        7..=11 => {
            delays.resize(12, None);
            limits.resize(12, (None, None));
        }
        _ => {}
    }
    let pick = |index: usize| delays.get(index).copied().flatten();
    let min = |a: usize, b: usize| min_opt(pick(a), pick(b));
    let max = |a: usize, b: usize| max_opt(pick(a), pick(b));
    // Which of the first two values is the later and the earlier one: the
    // limits of a transition that takes the maximum or the minimum of rise
    // and fall go with it.
    let late = usize::from(pick(1) > pick(0));
    let early = usize::from(pick(1) < pick(0));
    let (delay, slot): (Vec<Option<Femtoseconds>>, Vec<usize>) = match delays.len() {
        1 => (vec![pick(0); 12], vec![0; 12]),
        2 => (
            vec![
                pick(0),
                pick(1),
                pick(0),
                pick(0),
                pick(1),
                pick(1),
                pick(0),
                pick(0),
                pick(1),
                pick(1),
                max(0, 1),
                min(0, 1),
            ],
            vec![0, 1, 0, 0, 1, 1, 0, 0, 1, 1, late, early],
        ),
        3 => (
            vec![
                pick(0),
                pick(1),
                pick(2),
                pick(0),
                pick(2),
                pick(1),
                min(0, 2),
                pick(0),
                min(1, 2),
                pick(1),
                pick(2),
                min(0, 1),
            ],
            vec![0, 1, 2, 0, 2, 1, 0, 0, 1, 1, 2, early],
        ),
        6 => (
            vec![
                pick(0),
                pick(1),
                pick(2),
                pick(3),
                pick(4),
                pick(5),
                min(0, 2),
                max(0, 3),
                min(1, 4),
                max(1, 5),
                max(2, 4),
                min(3, 5),
            ],
            vec![0, 1, 2, 3, 4, 5, 0, 0, 1, 1, 2, 3],
        ),
        12 => (delays.clone(), (0..12).collect()),
        _ => (vec![None; 12], vec![0; 12]),
    };
    Slots {
        delay: delay.try_into().expect("twelve transitions"),
        limits: std::array::from_fn(|index| limits.get(slot[index]).copied().unwrap_or_default()),
    }
}

impl Timing {
    fn of(delay: Transitions) -> Timing {
        Timing {
            delay,
            reject: [None; 12],
            error: [None; 12],
            reject_percent: [None; 12],
            error_percent: [None; 12],
        }
    }

    fn apply(&mut self, mode: DelayMode, slots: &Slots) {
        for index in 0..12 {
            let prior = self.delay[index];
            match mode {
                DelayMode::Absolute => {
                    if slots.delay[index].is_some() {
                        self.delay[index] = slots.delay[index];
                    }
                }
                DelayMode::Increment => self.delay[index] = add(prior, slots.delay[index]),
            }
            let (reject, error) = slots.limits[index];
            for (limit, limits, percents) in [
                (reject, &mut self.reject, &mut self.reject_percent),
                (error, &mut self.error, &mut self.error_percent),
            ] {
                let Some(limit) = limit else {
                    continue;
                };
                let percent = percents[index].take();
                // An increment adds to the limit as it was, and one that
                // would make it negative clamps it to zero (IEEE 1364-2001
                // §16.5).
                limits[index] = match mode {
                    DelayMode::Absolute => Some(limit),
                    DelayMode::Increment => {
                        let old = match percent {
                            Some(percent) => prior.and_then(|delay| percentage(delay, percent)),
                            None => limits[index].or(prior),
                        };
                        add_limit(old, limit)
                    }
                };
            }
        }
    }
}

/// A [`Percent`] of a delay, to the nearest femtosecond.
fn percentage(delay: Femtoseconds, percent: Percent) -> Option<Femtoseconds> {
    const WHOLE: i128 = 100 * 10i128.pow(15);
    let product = i128::from(delay).checked_mul(i128::from(percent))?;
    Femtoseconds::try_from((product + WHOLE / 2).div_euclid(WHOLE)).ok()
}

impl PortRef {
    /// The bits the port names: the lowest, counted from the least
    /// significant bit of its object, and how many.
    fn bits(self, design: &Design) -> (u64, u64) {
        let ty = design.r#type(design.object(self.object).ty);
        let width = ty.width().unwrap_or(1);
        let (Some((left, right)), Some(range)) = (self.select, ty.select_range()) else {
            return (0, width);
        };
        let unit = u64::try_from(u128::from(width) / range.size()).unwrap_or(1);
        let place = |index: i64| range.right.abs_diff(index);
        let low = place(left).min(place(right));
        let count = left.abs_diff(right) + 1;
        (low * unit, count * unit)
    }

    fn overlaps(self, design: &Design, other: PortRef) -> bool {
        if (self.instance, self.object) != (other.instance, other.object) {
            return false;
        }
        let ((low, width), (from, size)) = (self.bits(design), other.bits(design));
        low < from + size && from < low + width
    }
}

/// A bit of an object, as the port connections of a design join them.
type NetBit = (ObjectId, u64);

/// The bits the port connections of a design join: a union-find over them.
/// An actual that is an expression of another kind than a name, a select
/// with constant bounds or a concatenation drives a net of its own.
struct Nets {
    parents: HashMap<NetBit, NetBit>,
}

impl Nets {
    fn of(design: &Design) -> Nets {
        let mut nets = Nets {
            parents: HashMap::new(),
        };
        for (index, instance) in design.instances().iter().enumerate() {
            let id = InstanceId::from(index as u32);
            let Some(scope) = instance.scope else {
                continue;
            };
            let ports = &design.def(instance.def).ports;
            for connection in &instance.connections {
                let (Some(port), Some(actual)) = (connection.port, connection.expr) else {
                    continue;
                };
                let inner = match design.port_select(id, port as usize) {
                    Some(expr) => bits_of(design, expr),
                    None => ports
                        .get(port as usize)
                        .map(|port| port.object_name())
                        .and_then(|name| design.lookup(scope, name))
                        .map(|object| whole(design, object)),
                };
                let (Some(inner), Some(outer)) = (inner, bits_of(design, actual)) else {
                    continue;
                };
                for (inner, outer) in inner.into_iter().zip(outer) {
                    let (inner, outer) = (nets.root(inner), nets.root(outer));
                    if inner != outer {
                        nets.parents.insert(inner, outer);
                    }
                }
            }
        }
        nets
    }

    fn root(&mut self, bit: NetBit) -> NetBit {
        let mut current = bit;
        while let Some(&parent) = self.parents.get(&current) {
            // Halve the path on the way up.
            if let Some(&above) = self.parents.get(&parent) {
                self.parents.insert(current, above);
            }
            current = parent;
        }
        current
    }

    /// Whether a bit of one port and a bit of the other are one net.
    fn joins(&mut self, design: &Design, source: PortRef, load: PortRef) -> bool {
        let mut roots = HashSet::new();
        let (low, width) = source.bits(design);
        for bit in low..low + width {
            roots.insert(self.root((source.object, bit)));
        }
        let (low, width) = load.bits(design);
        (low..low + width).any(|bit| roots.contains(&self.root((load.object, bit))))
    }
}

fn whole(design: &Design, object: ObjectId) -> Vec<NetBit> {
    let width = design.r#type(design.object(object).ty).width().unwrap_or(1);
    (0..width).map(|bit| (object, bit)).collect()
}

/// The bits an expression names, the least significant one first.
fn bits_of(design: &Design, expr: ExprId) -> Option<Vec<NetBit>> {
    match &design.expr(expr).kind {
        ExprKind::Ref(object) => Some(whole(design, *object)),
        ExprKind::Concat(parts) => {
            let mut bits = Vec::new();
            for part in parts.iter().rev() {
                bits.extend(bits_of(design, *part)?);
            }
            Some(bits)
        }
        ExprKind::Select { base, select } => {
            let ExprKind::Ref(object) = design.expr(*base).kind else {
                return None;
            };
            let all = whole(design, object);
            let ty = design.r#type(design.object(object).ty);
            let range = ty.select_range()?;
            let unit = i64::try_from(all.len() as u128 / range.size()).ok()?;
            let index = |expr: ExprId| constant_index(design, expr);
            let up = if range.left >= range.right { 1 } else { -1 };
            let place = |index: i64| (index - range.right) * up;
            let (first, last) = match select {
                Select::Bit(bit) => (index(*bit)?, index(*bit)?),
                Select::Part { left, right } => (index(*left)?, index(*right)?),
                Select::Up { base, width } => {
                    let base = index(*base)?;
                    (base, base.checked_add(index(*width)? - 1)?)
                }
                Select::Down { base, width } => {
                    let base = index(*base)?;
                    (base, base.checked_sub(index(*width)? - 1)?)
                }
            };
            let low = place(first).min(place(last));
            let high = place(first).max(place(last));
            let start = usize::try_from(low.checked_mul(unit)?).ok()?;
            let end = usize::try_from((high + 1).checked_mul(unit)?).ok()?;
            all.get(start..end).map(<[NetBit]>::to_vec)
        }
        _ => None,
    }
}

/// An index of a connection: what elaboration evaluated, or a literal or a
/// parameter.
fn constant_index(design: &Design, expr: ExprId) -> Option<i64> {
    if let Some(&index) = design.specify_facts().select_constants.get(&expr) {
        return Some(index);
    }
    let value = match &design.expr(expr).kind {
        ExprKind::Const(value) => value,
        ExprKind::Ref(object) => match &design.object(*object).kind {
            ObjKind::Param {
                value: Some(value), ..
            } => value,
            _ => return None,
        },
        _ => return None,
    };
    let Const::Int { value, signed } = value else {
        return None;
    };
    let bits = value.to_u128()?;
    if *signed {
        i64::try_from(sign_extended(bits, value.width())).ok()
    } else {
        i64::try_from(bits).ok()
    }
}

/// The value of the low `width` bits of `bits` in two's complement.
fn sign_extended(bits: u128, width: u32) -> i128 {
    let spare = 128u32.saturating_sub(width).min(127);
    ((bits << spare) as i128) >> spare
}
