//! Annotates an elaborated design with the delay and timing-check tables of
//! an SDF file: the match between the two tables that IEEE 1364-2001 §16.2
//! defines, on the semantics of OVI SDF 3.0, chapter 2 ("The Annotator") and
//! chapter 3 ("Using the Standard Delay Format").
//!
//! [`annotate`] takes a design, the tables [`super::read`] gives, the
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
//! path. A timing check entry matches by its type, its terminals, its edges
//! and its conditions (SDF 3.0 §3-27, §3-28; IEEE 1364-2001 §16.2.2): an
//! edge or a condition the entry carries must be the check's own, and one it
//! does not carry matches any. `ABSOLUTE` replaces and `INCREMENT` adds (SDF
//! 3.0 §3-15); a timing check is always replaced. A null slot changes
//! nothing (SDF 3.0 §3-17, §3-18), and where two entries meet the later one
//! wins (SDF 3.0 §3-8).

use std::fmt;

use iapyx_value::Bit;

use crate::design::{
    BinaryOp, Const, Design, Direction, ExprId, ExprKind, InstanceId, ModulePath, ObjKind,
    ObjectId, PathCondition as DesignCondition, PathId, ScopeId, Select, TimeUnit, TimingCheckEdge,
    TimingCheckEvent, TimingCheckId, TimingCheckKind, UnaryOp,
};
use crate::typing::scope::identifier_key;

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
}

/// The delays of a module path with its pulse limits (IEEE 1364-2001
/// §14.6; SDF 3.0 §3-12 to §3-14, §3-18). A limit that is `None` is the
/// delay of its transition; where [`Self::percent`] is set, the limits are
/// that percentage of the delay of the transition that ended the pulse
/// instead, for every transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathTiming {
    pub path: PathId,
    pub delay: Transitions,
    pub reject: Transitions,
    pub error: Transitions,
    /// `PATHPULSEPERCENT`: the rejection and the error limit, in [`Percent`].
    pub percent: Option<(Percent, Percent)>,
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
/// (`NETDELAY`) (IEEE 1364-2001 §16.2.4; SDF 3.0 §3-22, §3-23).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interconnect {
    /// `None` for `PORT` and `NETDELAY`.
    pub source: Option<PortRef>,
    pub load: PortRef,
    pub delay: Transitions,
}

/// The value of a specparam a `LABEL` entry annotates (IEEE 1364-2001
/// §16.2.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelValue {
    pub object: ObjectId,
    pub value: Option<Femtoseconds>,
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

/// Annotates `design` with `file` at `scope`, the instance `$sdf_annotate`
/// names, or the one the call stands in (IEEE 1364-2001 §17.2.9): the cell
/// without an `INSTANCE` path is that instance and the paths of the others
/// start there (SDF 3.0 §3-9, §3-10). A cell with `INSTANCE *` annotates
/// every instance of its cell type below `scope`, itself included (SDF 3.0
/// §3-10, §3-11). Every time is read at `corner`.
pub fn annotate(design: &Design, file: &SdfFile, scope: InstanceId, corner: Corner) -> Annotation {
    let paths = design
        .paths()
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let scale = Scale::of(design, path.instance);
            let mut timing = PathTiming {
                path: PathId::from(index as u32),
                delay: expand_design(&eval_list(design, &path.delays, scale, corner)),
                reject: [None; 12],
                error: [None; 12],
                percent: None,
            };
            // The limits a `PATHPULSE$` specparam gives the path, before
            // SDF; without one each limit is the delay (IEEE 1364-2001
            // §14.6).
            if let Some(limits) = path.pulse_limits {
                timing.reject = [eval_time(design, limits.reject, scale, corner); 12];
                timing.error = [eval_time(design, limits.error, scale, corner); 12];
            }
            timing
        })
        .collect();
    let checks = design
        .timing_checks()
        .iter()
        .enumerate()
        .map(|(index, check)| {
            let scale = Scale::of(design, check.instance);
            CheckTiming {
                check: TimingCheckId::from(index as u32),
                limits: eval_list(design, &check.limits, scale, corner),
                threshold: check
                    .threshold
                    .and_then(|expr| eval_time(design, expr, scale, corner)),
            }
        })
        .collect();
    let mut annotator = Annotator {
        design,
        corner,
        paths,
        checks,
        interconnects: Vec::new(),
        labels: Vec::new(),
        warnings: Vec::new(),
        counts: Counts::default(),
        on_ports: Vec::new(),
    };
    let subtree = subtree(design, scope);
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
            Instance::Path(path) => match resolve(design, scope, path) {
                Ok(instance) => vec![instance],
                Err(reason) => {
                    annotator.warn(cell.position, format!("no instance {reason}"));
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
        for entry in &cell.delays {
            annotator.delay_entry(&instances, entry);
        }
        for check in &cell.checks {
            annotator.check_entry(&instances, check);
        }
        for label in &cell.labels {
            annotator.label_entry(&instances, label);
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
    /// The power of ten of the unit, `-12` for a picosecond.
    unit_exponent: i32,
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
            unit_exponent: unit.unit.exponent() + magnitude_exponent(unit.magnitude),
        }
    }

    /// A value in the unit as femtoseconds at the precision: a fraction of
    /// the precision is rounded to the nearest one, away from zero at a
    /// half (IEEE 1364-2001 clause 19).
    fn femtoseconds(self, value: Number) -> Option<Femtoseconds> {
        let units = value.as_f64()?;
        let fs = units * self.unit_fs;
        let steps = (fs / self.precision_fs).abs().round() * self.precision_fs;
        let fs = steps.copysign(fs);
        (fs.is_finite() && fs.abs() <= i64::MAX as f64).then_some(fs as i64)
    }
}

fn magnitude_exponent(magnitude: u8) -> i32 {
    match magnitude {
        100 => 2,
        10 => 1,
        _ => 0,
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
    warnings: Vec<Warning>,
    counts: Counts,
    /// The kinds that have annotated each port, in the order they came.
    on_ports: Vec<(PortRef, OnPort, Position)>,
}

impl<'a> Annotator<'a> {
    fn warn(&mut self, position: Position, message: String) {
        self.warnings.push(Warning { position, message });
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
        let (Some(reject), Some(error)) = (reject, error) else {
            let keyword = if percent {
                "PATHPULSEPERCENT"
            } else {
                "PATHPULSE"
            };
            return self.warn(position, format!("{keyword} gives no limit"));
        };
        let mut found = false;
        for instance in instances {
            for id in self.design.paths_of(*instance) {
                if !self.path_pair_matches(id, &pulse.path) {
                    continue;
                }
                found = true;
                let timing = &mut self.paths[id.index()];
                // The later of a `PATHPULSE` and a `PATHPULSEPERCENT` wins.
                timing.percent = percent.then_some((reject, error));
                timing.reject = if percent {
                    [None; 12]
                } else {
                    [Some(reject); 12]
                };
                timing.error = if percent {
                    [None; 12]
                } else {
                    [Some(error); 12]
                };
            }
        }
        let keyword = if percent {
            "PATHPULSEPERCENT"
        } else {
            "PATHPULSE"
        };
        self.count_or_warn(found, position, keyword, |counts| {
            if percent {
                counts.path_pulse_percent += 1;
            } else {
                counts.path_pulse += 1;
            }
        });
    }

    /// Whether a `PATHPULSE` names a path: both of its ports, or none.
    fn path_pair_matches(&self, id: PathId, pair: &Option<(Path, Path)>) -> bool {
        let Some((input, output)) = pair else {
            return true;
        };
        let path = self.design.path(id);
        let (Ok(input), Ok(output)) = (
            self.resolve_port(path.instance, input),
            self.resolve_port(path.instance, output),
        ) else {
            return false;
        };
        self.has_terminals(path, Some(input.object), Some(output.object))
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
                if !self.has_terminals(path, Some(from.object), Some(to.object))
                    || !self.condition_matches(path, condition)
                    || !self.edge_matches(path, input.edge)
                {
                    continue;
                }
                found = true;
                self.apply_path(id, mode, values);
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

    /// Whether a module path connects the two ports: the input among its
    /// sources and the output among its destinations (SDF 3.0 §3-19).
    fn has_terminals(
        &self,
        path: &ModulePath,
        input: Option<ObjectId>,
        output: Option<ObjectId>,
    ) -> bool {
        let among = |terms: &[ExprId], wanted: Option<ObjectId>| {
            wanted.is_none_or(|wanted| {
                terms
                    .iter()
                    .any(|term| self.root_object(*term) == Some(wanted))
            })
        };
        among(&path.sources, input) && among(&path.destinations, output)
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
                same_condition(&sdf.text, &self.design.expr_text(*expr))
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

    fn apply_path(&mut self, id: PathId, mode: DelayMode, values: &[DelayValue]) {
        let slots = expand_sdf(values, |value| self.chosen(value));
        let timing = &mut self.paths[id.index()];
        for index in 0..12 {
            match mode {
                DelayMode::Absolute => {
                    if slots.delay[index].is_some() {
                        timing.delay[index] = slots.delay[index];
                    }
                }
                DelayMode::Increment => {
                    timing.delay[index] = add(timing.delay[index], slots.delay[index])
                }
            }
            if let Some((reject, error)) = slots.limits[index] {
                timing.percent = None;
                let delay = timing.delay[index];
                let (old_reject, old_error) = (timing.reject[index], timing.error[index]);
                // An increment that would make a limit negative clamps it
                // to zero (IEEE 1364-2001 §16.5).
                timing.reject[index] = match mode {
                    DelayMode::Absolute => Some(reject),
                    DelayMode::Increment => add_limit(old_reject.or(delay), reject),
                };
                timing.error[index] = match mode {
                    DelayMode::Absolute => Some(error),
                    DelayMode::Increment => add_limit(old_error.or(delay), error),
                };
            }
        }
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
                let ends_here = output.is_none_or(|output| {
                    path.destinations
                        .iter()
                        .any(|destination| self.root_object(*destination) == Some(output.object))
                });
                if !ends_here {
                    continue;
                }
                any = true;
                self.apply_path(id, mode, values);
                let output = output.or_else(|| {
                    path.destinations
                        .first()
                        .and_then(|destination| self.root_object(*destination))
                        .map(|object| PortRef {
                            instance: *instance,
                            object,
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
            if port_only && !matches!(direction(load), Some(Direction::Input | Direction::Inout)) {
                reason.get_or_insert(format!(
                    "{keyword}: {} is not an input port",
                    self.port_text(load)
                ));
                continue;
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
                        delay: [None; 12],
                    });
                    self.interconnects.len() - 1
                });
            let slots = expand_sdf(values, |value| self.chosen(value));
            let delay = &mut self.interconnects[index].delay;
            for index in 0..12 {
                match mode {
                    DelayMode::Absolute => {
                        if slots.delay[index].is_some() {
                            delay[index] = slots.delay[index];
                        }
                    }
                    DelayMode::Increment => delay[index] = add(delay[index], slots.delay[index]),
                }
            }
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
            if self
                .on_ports
                .iter()
                .any(|(found, found_kind, _)| *found == port && *found_kind == other)
            {
                self.warn(
                    position,
                    format!("{pair} both annotate {}", self.port_text(port)),
                );
                self.on_ports.retain(|(found, _, _)| *found != port);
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
            let old = self
                .labels
                .iter()
                .find(|found| found.object == object)
                .map_or_else(
                    || match &self.design.object(object).kind {
                        ObjKind::Specparam {
                            value: Some(value), ..
                        } => scale.femtoseconds(Number::from_const(value, scale)),
                        _ => None,
                    },
                    |found| found.value,
                );
            let value = match label.mode {
                DelayMode::Absolute => Some(value),
                DelayMode::Increment => add(old, Some(value)),
            };
            match self.labels.iter().position(|found| found.object == object) {
                Some(index) => self.labels[index].value = value,
                None => self.labels.push(LabelValue { object, value }),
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
                for (slot, value) in slots.iter().zip(&limits) {
                    if value.is_some() {
                        timing.limits[*slot] = *value;
                    }
                }
            }
        }
        if !found {
            return self.warn(
                entry.position,
                reason.unwrap_or_else(|| format!("{keyword} matched no timing check")),
            );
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
        self.event_matches(
            instance,
            &check.reference,
            shape.reference,
            shape.stamp,
            "reference",
        )?;
        if let (Some(data), Some(event)) = (shape.data, check.data.as_ref()) {
            self.event_matches(instance, event, data, shape.check, "data")?;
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
        condition: Option<&Condition>,
        role: &str,
    ) -> Result<(), String> {
        let resolved = self
            .resolve_port(instance, &port.port.port)
            .map_err(|why| format!("{role} port: {why}"))?;
        if self.root_object(event.signal) != Some(resolved.object) {
            return Err(format!(
                "{role} port {} is not the check's",
                self.design.object(resolved.object).name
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
        // `SCOND` and `CCOND` take precedence over a `COND` on a port (SDF
        // 3.0 §3-27).
        let sdf = condition.or(port.condition.as_ref());
        match (sdf, event.condition) {
            (None, _) => Ok(()),
            (Some(sdf), Some(expr)) => {
                if same_condition(&sdf.text, &self.design.expr_text(expr)) {
                    Ok(())
                } else {
                    Err(format!(
                        "{role} port condition `{}` is not the check's `{}`",
                        sdf.text,
                        self.design.expr_text(expr)
                    ))
                }
            }
            (Some(sdf), None) => Err(format!(
                "{role} port has condition `{}` and the check none",
                sdf.text
            )),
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
        let holder = resolve(self.design, instance, &Path(parents.to_vec()))?;
        let scope = self
            .design
            .instance(holder)
            .scope
            .ok_or("names a port of a primitive")?;
        let name = segment_name(last);
        let object = self
            .design
            .objects_of(holder)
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
        Ok(PortRef {
            instance: holder,
            object,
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
        format!(
            "{} of {}",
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

/// Which Verilog checks an entry annotates and which of their limits it
/// gives (IEEE 1364-2001 §16.2.2, Table 63).
struct Shape<'e> {
    keyword: &'static str,
    /// The Verilog checks with the indexes of the limits the entry gives.
    targets: Vec<(TimingCheckKind, &'static [usize])>,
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
    Vec<(TimingCheckKind, &'static [usize])>,
    &'e CheckPort,
    Option<&'e CheckPort>,
    Vec<&'e Value>,
);

impl<'e> Shape<'e> {
    fn of(kind: &'e CheckKind) -> Shape<'e> {
        use TimingCheckKind::*;
        // The port of a check: the data port first, as SDF writes it, and
        // the clock or the control port second; the reference event of a
        // Verilog check is the clock and its data event the control.
        let (keyword, targets, reference, data, limits): ShapeParts<'e> = match kind {
            CheckKind::Setup {
                data,
                reference,
                limit,
            } => (
                "SETUP",
                vec![(Setup, &[0]), (SetupHold, &[0])],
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
                vec![(Hold, &[0]), (SetupHold, &[1])],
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
                vec![(Recovery, &[0]), (RecRem, &[0])],
                reference,
                Some(control),
                vec![limit],
            ),
            CheckKind::Removal {
                control,
                reference,
                limit,
            } => (
                "REMOVAL",
                vec![(Removal, &[0]), (RecRem, &[1])],
                reference,
                Some(control),
                vec![limit],
            ),
            CheckKind::Skew {
                stamp,
                check,
                limit,
            } => ("SKEW", vec![(Skew, &[0])], stamp, Some(check), vec![limit]),
            CheckKind::Width { port, limit } => {
                ("WIDTH", vec![(Width, &[0])], port, None, vec![limit])
            }
            CheckKind::Period { port, limit } => {
                ("PERIOD", vec![(Period, &[0])], port, None, vec![limit])
            }
            CheckKind::NoChange {
                control,
                data,
                setup,
                hold,
            } => {
                return Shape {
                    keyword: "NOCHANGE",
                    targets: vec![(NoChange, &[0, 1])],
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
                    targets: vec![(SetupHold, &[0, 1])],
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
                    targets: vec![(RecRem, &[0, 1])],
                    reference,
                    data: Some(control),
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

    fn slots_for(&self, kind: TimingCheckKind) -> Option<&'static [usize]> {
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
fn resolve(design: &Design, root: InstanceId, path: &Path) -> Result<InstanceId, String> {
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
    Ok(current)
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

/// The delays a design path declares, expanded to the twelve transitions by
/// Table 30-2 of IEEE 1800 §30.5.1 (Table 47 of IEEE 1364-2001 §14.3.1).
fn expand_design(values: &[Option<Femtoseconds>]) -> Transitions {
    let pick = |index: usize| values.get(index).copied().flatten();
    let min = |a: usize, b: usize| min_opt(pick(a), pick(b));
    let max = |a: usize, b: usize| max_opt(pick(a), pick(b));
    match values.len() {
        1 => [values[0]; 12],
        2 => [
            pick(0),
            pick(1),
            min(0, 1),
            pick(0),
            min(0, 1),
            pick(1),
            min(0, 1),
            pick(0),
            min(0, 1),
            pick(1),
            min(0, 1),
            min(0, 1),
        ],
        3 => [
            pick(0),
            pick(1),
            pick(2),
            pick(2),
            pick(2),
            pick(2),
            min(0, 2),
            max(0, 2),
            min(1, 2),
            max(1, 2),
            pick(2),
            min(0, 1),
        ],
        6 => [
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
        12 => values.try_into().expect("twelve values"),
        _ => [None; 12],
    }
}

/// The delays of a list of `delval`s over the twelve transitions, with the
/// pulse limits each value gives its transitions (SDF 3.0 §3-17, §3-18).
struct Slots {
    delay: Transitions,
    /// The rejection and the error limit a `delval` gives the transition.
    limits: [Option<(Femtoseconds, Femtoseconds)>; 12],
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
        limits.push(reject.zip(error));
    }
    // Four or five values are six with the last left out, and seven to
    // eleven are twelve (SDF 3.0 §3-18).
    match delays.len() {
        4 | 5 => {
            delays.resize(6, None);
            limits.resize(6, None);
        }
        7..=11 => {
            delays.resize(12, None);
            limits.resize(12, None);
        }
        _ => {}
    }
    let pick = |index: usize| delays.get(index).copied().flatten();
    let min = |a: usize, b: usize| min_opt(pick(a), pick(b));
    let max = |a: usize, b: usize| max_opt(pick(a), pick(b));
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
                pick(0),
                pick(1),
            ],
            vec![0, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 1],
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
            vec![0, 1, 2, 0, 2, 1, 0, 0, 1, 1, 2, 0],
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
        limits: std::array::from_fn(|index| limits.get(slot[index]).copied().flatten()),
    }
}

fn eval_list(
    design: &Design,
    exprs: &[ExprId],
    scale: Scale,
    corner: Corner,
) -> Vec<Option<Femtoseconds>> {
    exprs
        .iter()
        .map(|expr| eval_time(design, *expr, scale, corner))
        .collect()
}

fn eval_time(design: &Design, expr: ExprId, scale: Scale, corner: Corner) -> Option<Femtoseconds> {
    scale.femtoseconds(
        Evaluator {
            design,
            scale,
            corner,
        }
        .value(expr),
    )
}

/// The delays a design writes, evaluated at the corner in the unit of the
/// instance: literals, parameters, the operators of IEEE 1364-2005 §5.1 on
/// known integers and reals, and a select of a constant. What reads a net,
/// a variable or an `x` is unknown.
struct Evaluator<'a> {
    design: &'a Design,
    scale: Scale,
    corner: Corner,
}

#[derive(Clone, Copy, Debug)]
enum Number {
    /// The low `width` bits of an integer, unsigned; `signed` reads them
    /// two's complement.
    Int {
        bits: i128,
        width: u32,
        signed: bool,
    },
    Real(f64),
    Unknown,
}

impl Number {
    fn from_const(value: &Const, scale: Scale) -> Number {
        match value {
            Const::Int { value, signed } => Number::Int {
                bits: low_bits(value),
                width: value.width(),
                signed: *signed,
            },
            // A fill literal takes the width of its context, which a
            // constant of the design does not hold.
            Const::Fill(_) | Const::Str(_) | Const::Type(_) | Const::Array(_) => Number::Unknown,
            Const::Real(value) => Number::Real(*value),
            Const::Time { value, unit } => {
                Number::Real(value * 10f64.powi(unit.exponent() - scale.unit_exponent))
            }
        }
    }

    fn flag(self) -> Option<bool> {
        match self {
            Number::Int { bits, .. } => Some(bits != 0),
            Number::Real(value) => Some(value != 0.0),
            Number::Unknown => None,
        }
    }

    /// The integer, sign-extended when signed.
    fn signed(self) -> Option<i128> {
        match self {
            Number::Int {
                bits,
                width,
                signed,
            } => Some(extend(bits & mask(width), width, signed)),
            Number::Real(value) => Some(value.round() as i128),
            Number::Unknown => None,
        }
    }

    fn as_f64(self) -> Option<f64> {
        match self {
            Number::Int {
                bits,
                width,
                signed,
            } => Some(if signed {
                extend(bits & mask(width), width, true) as f64
            } else {
                (bits & mask(width)) as f64
            }),
            Number::Real(value) => Some(value),
            Number::Unknown => None,
        }
    }
}

fn flag_value(value: bool) -> Number {
    Number::Int {
        bits: value as i128,
        width: 1,
        signed: false,
    }
}

fn mask(width: u32) -> i128 {
    if width >= 128 {
        -1
    } else {
        (1i128 << width) - 1
    }
}

fn extend(bits: i128, width: u32, signed: bool) -> i128 {
    if !signed || width == 0 || width >= 128 {
        return bits;
    }
    if bits & (1i128 << (width - 1)) != 0 {
        bits | !mask(width)
    } else {
        bits
    }
}

/// The low 128 bits of a vector, whatever its width and its `x` bits.
fn low_bits(value: &iapyx_value::Vec4) -> i128 {
    if let Some(bits) = value.to_u128() {
        return bits as i128;
    }
    let mut bits = 0;
    for index in 0..value.width().min(128) {
        if value.bit(index) == Bit::One {
            bits |= 1 << index;
        }
    }
    bits
}

impl<'a> Evaluator<'a> {
    fn value(&self, expr: ExprId) -> Number {
        match &self.design.expr(expr).kind {
            ExprKind::Const(value) => Number::from_const(value, self.scale),
            ExprKind::Ref(object) => match &self.design.object(*object).kind {
                ObjKind::Param {
                    value: Some(value), ..
                }
                | ObjKind::Specparam {
                    value: Some(value), ..
                } => Number::from_const(value, self.scale),
                _ => Number::Unknown,
            },
            ExprKind::Unary { op, operand } => self.unary(*op, self.value(*operand)),
            ExprKind::Binary { op, lhs, rhs } => {
                self.binary(*op, self.value(*lhs), self.value(*rhs))
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
            } => match self.value(*cond).flag() {
                Some(true) => self.value(*then),
                Some(false) => self.value(*otherwise),
                None => Number::Unknown,
            },
            ExprKind::Select { base, select } => self.select(self.value(*base), select),
            ExprKind::MinTypMax { min, typ, max } => match self.corner {
                Corner::Min => self.value(*min),
                Corner::Typ => self.value(*typ),
                Corner::Max => self.value(*max),
            },
            _ => Number::Unknown,
        }
    }

    fn unary(&self, op: UnaryOp, operand: Number) -> Number {
        match op {
            UnaryOp::Plus => operand,
            UnaryOp::Minus => match operand {
                Number::Real(value) => Number::Real(-value),
                Number::Int {
                    bits,
                    width,
                    signed,
                } => Number::Int {
                    bits: bits.wrapping_neg() & mask(width),
                    width,
                    signed,
                },
                Number::Unknown => Number::Unknown,
            },
            UnaryOp::LogicalNot => operand
                .flag()
                .map_or(Number::Unknown, |value| flag_value(!value)),
            UnaryOp::BitNot => match operand {
                Number::Int {
                    bits,
                    width,
                    signed,
                } => Number::Int {
                    bits: !bits & mask(width),
                    width,
                    signed,
                },
                Number::Real(_) | Number::Unknown => Number::Unknown,
            },
            UnaryOp::ReduceAnd
            | UnaryOp::ReduceNand
            | UnaryOp::ReduceOr
            | UnaryOp::ReduceNor
            | UnaryOp::ReduceXor
            | UnaryOp::ReduceXnor => match operand {
                Number::Int { bits, width, .. } => {
                    let bits = (bits & mask(width)) as u128;
                    let ones = bits.count_ones();
                    let all = width == 0 || ones == width;
                    let odd = ones % 2 == 1;
                    let result = match op {
                        UnaryOp::ReduceAnd => all,
                        UnaryOp::ReduceNand => !all,
                        UnaryOp::ReduceOr => bits != 0,
                        UnaryOp::ReduceNor => bits == 0,
                        UnaryOp::ReduceXor => odd,
                        _ => !odd,
                    };
                    flag_value(result)
                }
                Number::Real(_) | Number::Unknown => Number::Unknown,
            },
        }
    }

    fn binary(&self, op: BinaryOp, lhs: Number, rhs: Number) -> Number {
        // A real operand makes an arithmetic operation real; a shift, a
        // bitwise operator and a remainder round it to an integer (IEEE
        // 1364-2005 §5.4.1, §5.5).
        let real = |value: &Number| matches!(value, Number::Real(_));
        let integral = matches!(
            op,
            BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor
                | BinaryOp::BitXnor
                | BinaryOp::Rem
                | BinaryOp::ShiftLeft
                | BinaryOp::ShiftRight
                | BinaryOp::ArithShiftLeft
                | BinaryOp::ArithShiftRight
        );
        let (lhs, rhs) = if (real(&lhs) || real(&rhs)) && !integral {
            let real = |value: Number| value.as_f64().map_or(Number::Unknown, Number::Real);
            (real(lhs), real(rhs))
        } else if real(&lhs) || real(&rhs) {
            let int = |value: Number| match value {
                Number::Real(value) => Number::Int {
                    bits: value.round() as i128,
                    width: 128,
                    signed: true,
                },
                other => other,
            };
            (int(lhs), int(rhs))
        } else {
            (lhs, rhs)
        };
        match (lhs, rhs) {
            (Number::Real(a), Number::Real(b)) => match op {
                BinaryOp::Add => Number::Real(a + b),
                BinaryOp::Sub => Number::Real(a - b),
                BinaryOp::Mul => Number::Real(a * b),
                BinaryOp::Div => Number::Real(a / b),
                BinaryOp::Pow => Number::Real(a.powf(b)),
                BinaryOp::Less => flag_value(a < b),
                BinaryOp::LessEq => flag_value(a <= b),
                BinaryOp::Greater => flag_value(a > b),
                BinaryOp::GreaterEq => flag_value(a >= b),
                BinaryOp::Eq | BinaryOp::CaseEq | BinaryOp::WildcardEq => flag_value(a == b),
                BinaryOp::Ne | BinaryOp::CaseNe | BinaryOp::WildcardNe => flag_value(a != b),
                BinaryOp::LogicalAnd => flag_value(a != 0.0 && b != 0.0),
                BinaryOp::LogicalOr => flag_value(a != 0.0 || b != 0.0),
                BinaryOp::Implies => flag_value(a == 0.0 || b != 0.0),
                BinaryOp::Equiv => flag_value((a != 0.0) == (b != 0.0)),
                _ => Number::Unknown,
            },
            (
                Number::Int {
                    bits: a,
                    width: wa,
                    signed: sa,
                },
                Number::Int {
                    bits: b,
                    width: wb,
                    signed: sb,
                },
            ) => {
                let width = wa.max(wb).max(1);
                let signed = sa && sb;
                let (a, b) = (extend(a & mask(wa), wa, sa), extend(b & mask(wb), wb, sb));
                let int = |value: i128| Number::Int {
                    bits: value & mask(width),
                    width,
                    signed,
                };
                let order = if signed {
                    a.cmp(&b)
                } else {
                    (a & mask(width)).cmp(&(b & mask(width)))
                };
                match op {
                    BinaryOp::Add => int(a.wrapping_add(b)),
                    BinaryOp::Sub => int(a.wrapping_sub(b)),
                    BinaryOp::Mul => int(a.wrapping_mul(b)),
                    // Integer division truncates toward zero and a remainder
                    // takes the sign of its first operand.
                    BinaryOp::Div => {
                        if b != 0 {
                            int(a / b)
                        } else {
                            Number::Unknown
                        }
                    }
                    BinaryOp::Rem => {
                        if b != 0 {
                            int(a % b)
                        } else {
                            Number::Unknown
                        }
                    }
                    BinaryOp::Pow => match u32::try_from(b) {
                        Ok(power) => int(a.pow(power)),
                        Err(_) => Number::Unknown,
                    },
                    BinaryOp::Less => flag_value(order.is_lt()),
                    BinaryOp::LessEq => flag_value(order.is_le()),
                    BinaryOp::Greater => flag_value(order.is_gt()),
                    BinaryOp::GreaterEq => flag_value(order.is_ge()),
                    BinaryOp::Eq | BinaryOp::CaseEq | BinaryOp::WildcardEq => flag_value(a == b),
                    BinaryOp::Ne | BinaryOp::CaseNe | BinaryOp::WildcardNe => flag_value(a != b),
                    BinaryOp::LogicalAnd => flag_value(a != 0 && b != 0),
                    BinaryOp::LogicalOr => flag_value(a != 0 || b != 0),
                    BinaryOp::Implies => flag_value(a == 0 || b != 0),
                    BinaryOp::Equiv => flag_value((a == 0) == (b == 0)),
                    BinaryOp::BitAnd => int(a & b),
                    BinaryOp::BitOr => int(a | b),
                    BinaryOp::BitXor => int(a ^ b),
                    BinaryOp::BitXnor => int(!(a ^ b)),
                    BinaryOp::ShiftLeft | BinaryOp::ArithShiftLeft => int(a << b),
                    BinaryOp::ShiftRight => shift(a, b, width, signed, false),
                    BinaryOp::ArithShiftRight => shift(a, b, width, signed, true),
                }
            }
            _ => Number::Unknown,
        }
    }

    fn select(&self, base: Number, select: &Select) -> Number {
        let constant = |expr: ExprId| self.value(expr).signed();
        let Number::Int { bits, width, .. } = base else {
            return Number::Unknown;
        };
        // The bits from `low` to `high`, in range of the base.
        let range = |low: i128, high: i128| -> Option<Number> {
            let (low, high) = (low.min(high), low.max(high));
            if low < 0 || high >= width as i128 {
                return None;
            }
            let width = (high - low + 1) as u32;
            Some(Number::Int {
                bits: (bits >> low) & mask(width),
                width,
                signed: false,
            })
        };
        match select {
            Select::Bit(index) => constant(*index)
                .and_then(|index| range(index, index))
                .unwrap_or(Number::Unknown),
            Select::Part { left, right } => match (constant(*left), constant(*right)) {
                (Some(left), Some(right)) => range(left, right).unwrap_or(Number::Unknown),
                _ => Number::Unknown,
            },
            Select::Up { base, width } | Select::Down { base, width } => {
                match (constant(*base), constant(*width)) {
                    (Some(base), Some(width)) if width > 0 => {
                        let (low, high) = match select {
                            Select::Up { .. } => (base, base + width - 1),
                            _ => (base - width + 1, base),
                        };
                        range(low, high).unwrap_or(Number::Unknown)
                    }
                    _ => Number::Unknown,
                }
            }
        }
    }
}

/// `value` shifted right by `by`, read signed, in a result `width` wide: a
/// shift by the width or more leaves the sign under an arithmetic shift of
/// a signed operand and zero otherwise (IEEE 1364-2005 §5.5.1).
fn shift(value: i128, by: i128, width: u32, signed: bool, arithmetic: bool) -> Number {
    let int = |bits: i128| Number::Int {
        bits: bits & mask(width),
        width,
        signed,
    };
    if by < 0 || by >= width as i128 {
        return int(if arithmetic && signed && value < 0 {
            -1
        } else {
            0
        });
    }
    if arithmetic && signed {
        int(value >> by)
    } else {
        int((value & mask(width)) >> by)
    }
}
