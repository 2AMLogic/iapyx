//! The pending VPI callbacks of one simulation, for the seven reasons cocotb
//! registers (IEEE 1800-2017 §38.36). The registry runs nothing: its caller
//! says which point of a time step has been reached and takes what is due.
//!
//! The caller drives a simulation like this, delivering everything
//! [`Registry::next_due`] gives after each call:
//!
//! 1. [`Point::StartOfSimulation`].
//! 2. In each time step: [`Point::AfterDelay`]; then the events of the design,
//!    with [`Registry::value_changed`] for each change; then
//!    [`Point::ReadWriteSynch`]. Both points and the events repeat while
//!    [`Registry::is_pending`] says that either has work or events are left.
//! 3. [`Point::ReadOnlySynch`], repeated while it is pending.
//! 4. [`Registry::advance`] to the earlier of the next event of the design and
//!    [`Registry::next_deadline`], and back to 2.
//! 5. [`Point::EndOfSimulation`] when there is neither, or on a finish.
//!
//! Callbacks of one reason that are due together are delivered in the order
//! they were registered. The rules and what the reference simulators do are
//! in `docs/vpi.md`, under "Handles and callbacks".
//!
//! ```
//! use iapyx::vpi::callbacks::{Point, Registry, Trigger};
//!
//! let mut registry = Registry::new();
//! registry.register(Trigger::AfterDelay(25), "timer").unwrap();
//! let next = registry.next_deadline().unwrap();
//! registry.advance(next).unwrap();
//! registry.enter(Point::AfterDelay).unwrap();
//! assert_eq!(registry.next_due().unwrap().data, "timer");
//! assert!(registry.next_due().is_none());
//! ```

use std::collections::{BTreeMap, HashMap, VecDeque};

use super::handles::{HandleError, HandleTable, Token};
use super::Handle;

/// What a callback waits for: its reason, with what the reason needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// `cbStartOfSimulation`.
    StartOfSimulation,
    /// `cbEndOfSimulation`.
    EndOfSimulation,
    /// `cbAfterDelay`: a delay from now in units of the time precision.
    AfterDelay(u64),
    /// `cbValueChange` of the object this handle is of.
    ValueChange(Token),
    /// `cbReadWriteSynch`.
    ReadWriteSynch,
    /// `cbReadOnlySynch`.
    ReadOnlySynch,
    /// `cbNextSimTime`.
    NextSimTime,
}

/// A point of the simulation the caller has reached. The start of a later
/// time step, where `cbNextSimTime` is due, is [`Registry::advance`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    StartOfSimulation,
    /// The delays that end at the current time.
    AfterDelay,
    /// The events known so far in the time step have been run.
    ReadWriteSynch,
    /// The last event of the time step has been run.
    ReadOnlySynch,
    EndOfSimulation,
}

/// Why a callback was not registered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterError {
    /// The request schedules work at the current time in the read-only phase
    /// (IEEE 1800-2017 §38.36.2 and §4.4.2.9).
    ReadOnlyPhase,
    /// The handle of a value change does not resolve.
    Handle(HandleError),
    /// The handle of a value change is of a scope, a range or a selection
    /// with unpacked dimensions, which holds no value.
    NoValue,
}

/// Why the caller could not reach a point. The registry is left as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveError {
    /// Callbacks that are due have not been taken.
    Undelivered,
    /// A delay or a `cbReadWriteSynch` still waits at the current time.
    PendingWork,
    /// The time step is in its read-only phase.
    ReadOnlyPhase,
    /// The time is not later than the current one, or is later than a delay
    /// that waits.
    Time,
}

/// What [`Registry::remove`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// The callback was pending and will not be delivered.
    Removed,
    /// The callback had already fired or been removed; nothing changed.
    NotPending,
}

/// A callback to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delivery<T> {
    /// The handle registration returned.
    pub callback: Token,
    /// What the client registered with it.
    pub data: T,
}

/// Where a pending callback waits.
#[derive(Clone, Copy, Debug)]
enum Wait {
    Start,
    End,
    /// The time the delay ends, if time can get there, and the registration
    /// number that orders delays of one time.
    Delay(Option<u64>, u64),
    Value(Handle),
    ReadWrite,
    ReadOnly,
    NextTime,
}

/// What a callback handle stands for.
#[derive(Debug)]
pub struct Pending<T> {
    wait: Wait,
    data: T,
}

/// The pending callbacks and the handle table of one simulation. `T` is what
/// the client wants back when a callback is delivered.
#[derive(Debug)]
pub struct Registry<T> {
    handles: HandleTable<Pending<T>>,
    time: u64,
    read_only: bool,
    registrations: u64,
    start: Vec<Token>,
    end: Vec<Token>,
    delays: BTreeMap<(u64, u64), Token>,
    values: HashMap<Handle, Vec<Token>>,
    read_write: Vec<Token>,
    read_only_synch: Vec<Token>,
    next_time: Vec<Token>,
    due: VecDeque<Token>,
}

impl<T: Clone> Default for Registry<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> Registry<T> {
    /// A registry at time zero, before the start of simulation.
    pub fn new() -> Self {
        Registry {
            handles: HandleTable::new(),
            time: 0,
            read_only: false,
            registrations: 0,
            start: Vec::new(),
            end: Vec::new(),
            delays: BTreeMap::new(),
            values: HashMap::new(),
            read_write: Vec::new(),
            read_only_synch: Vec::new(),
            next_time: Vec::new(),
            due: VecDeque::new(),
        }
    }

    /// The handle table, to resolve object handles.
    pub fn handles(&self) -> &HandleTable<Pending<T>> {
        &self.handles
    }

    /// The handle table, to issue object and iterator handles.
    pub fn handles_mut(&mut self) -> &mut HandleTable<Pending<T>> {
        &mut self.handles
    }

    /// The current time, in units of the time precision.
    pub fn time(&self) -> u64 {
        self.time
    }

    /// Whether values may be written: not in the read-only phase.
    pub fn writes_allowed(&self) -> bool {
        !self.read_only
    }

    /// `vpi_register_cb`. A delay that ends after the last 64-bit time is
    /// accepted and never ends.
    pub fn register(&mut self, trigger: Trigger, data: T) -> Result<Token, RegisterError> {
        let wait = match trigger {
            Trigger::StartOfSimulation => Wait::Start,
            Trigger::EndOfSimulation => Wait::End,
            Trigger::AfterDelay(0) | Trigger::ReadWriteSynch if self.read_only => {
                return Err(RegisterError::ReadOnlyPhase)
            }
            Trigger::AfterDelay(delay) => {
                Wait::Delay(self.time.checked_add(delay), self.registrations)
            }
            Trigger::ValueChange(object) => {
                match self
                    .handles
                    .resolve(object)
                    .map_err(RegisterError::Handle)?
                {
                    object @ (Handle::Object(_)
                    | Handle::Select {
                        packed_depth: 0.., ..
                    }
                    | Handle::Part { .. }) => Wait::Value(object),
                    _ => return Err(RegisterError::NoValue),
                }
            }
            Trigger::ReadWriteSynch => Wait::ReadWrite,
            Trigger::ReadOnlySynch => Wait::ReadOnly,
            Trigger::NextSimTime => Wait::NextTime,
        };
        self.registrations += 1;
        let token = self.handles.insert_callback(Pending { wait, data });
        match wait {
            Wait::Delay(Some(time), order) => {
                self.delays.insert((time, order), token);
            }
            Wait::Delay(None, _) => {}
            _ => self.list(wait).push(token),
        }
        Ok(token)
    }

    /// `vpi_remove_cb`. The callback is not delivered afterwards, even when
    /// it is already due. It is an error only for a handle that is not of a
    /// callback this registry issued.
    pub fn remove(&mut self, callback: Token) -> Result<Removal, HandleError> {
        let wait = match self.handles.remove_callback(callback) {
            Ok(pending) => pending.wait,
            Err(HandleError::Freed) => return Ok(Removal::NotPending),
            Err(error) => return Err(error),
        };
        match wait {
            Wait::Delay(Some(time), order) => {
                self.delays.remove(&(time, order));
            }
            Wait::Delay(None, _) => {}
            _ => self.list(wait).retain(|&other| other != callback),
        }
        Ok(Removal::Removed)
    }

    /// The list a callback waits in, for every wait but a delay.
    fn list(&mut self, wait: Wait) -> &mut Vec<Token> {
        match wait {
            Wait::Start => &mut self.start,
            Wait::End => &mut self.end,
            Wait::Value(object) => self.values.entry(object).or_default(),
            Wait::ReadWrite => &mut self.read_write,
            Wait::ReadOnly => &mut self.read_only_synch,
            Wait::NextTime => &mut self.next_time,
            Wait::Delay(..) => unreachable!("delays are ordered by time"),
        }
    }

    /// The time the earliest waiting delay ends. A `cbNextSimTime` makes no
    /// time step of its own.
    pub fn next_deadline(&self) -> Option<u64> {
        self.delays.keys().next().map(|&(time, _)| time)
    }

    /// Whether [`Self::enter`] would make a callback due.
    pub fn is_pending(&self, point: Point) -> bool {
        match point {
            Point::StartOfSimulation => !self.start.is_empty(),
            Point::AfterDelay => self.next_deadline() == Some(self.time),
            Point::ReadWriteSynch => !self.read_write.is_empty(),
            Point::ReadOnlySynch => !self.read_only_synch.is_empty(),
            Point::EndOfSimulation => !self.end.is_empty(),
        }
    }

    /// Makes due the callbacks that wait for `point`. One registered while
    /// they are delivered waits for the next time the point is reached.
    /// [`Point::EndOfSimulation`] may be reached at any time and drops what
    /// was still due.
    pub fn enter(&mut self, point: Point) -> Result<(), DriveError> {
        if point == Point::EndOfSimulation {
            self.due = std::mem::take(&mut self.end).into();
            return Ok(());
        }
        if !self.due.is_empty() {
            return Err(DriveError::Undelivered);
        }
        match point {
            Point::StartOfSimulation => self.due.extend(self.start.drain(..)),
            Point::AfterDelay | Point::ReadWriteSynch if self.read_only => {
                return Err(DriveError::ReadOnlyPhase)
            }
            Point::AfterDelay => {
                while let Some(entry) = self.delays.first_entry() {
                    if entry.key().0 > self.time {
                        break;
                    }
                    self.due.push_back(entry.remove());
                }
            }
            Point::ReadWriteSynch => self.due.extend(self.read_write.drain(..)),
            Point::ReadOnlySynch => {
                if self.is_pending(Point::AfterDelay) || self.is_pending(Point::ReadWriteSynch) {
                    return Err(DriveError::PendingWork);
                }
                self.read_only = true;
                self.due.extend(self.read_only_synch.drain(..));
            }
            Point::EndOfSimulation => unreachable!("handled above"),
        }
        Ok(())
    }

    /// Starts the time step at `time`, which ends the read-only phase and
    /// makes every `cbNextSimTime` due.
    pub fn advance(&mut self, time: u64) -> Result<(), DriveError> {
        if !self.due.is_empty() {
            return Err(DriveError::Undelivered);
        }
        if time <= self.time || self.next_deadline().is_some_and(|end| time > end) {
            return Err(DriveError::Time);
        }
        self.time = time;
        self.read_only = false;
        self.due.extend(self.next_time.drain(..));
        Ok(())
    }

    /// Makes due the value-change callbacks of `object`, after those already
    /// due. They stay registered. Only those of this very handle are taken:
    /// an element or a bit of an object is a handle of its own, and the
    /// caller names each one that changed.
    pub fn value_changed(&mut self, object: Handle) {
        if let Some(callbacks) = self.values.get(&object) {
            self.due.extend(callbacks);
        }
    }

    /// The next callback to run, taken one at a time so that each may
    /// register and remove callbacks. Every reason but `cbValueChange` is
    /// spent by its delivery.
    pub fn next_due(&mut self) -> Option<Delivery<T>> {
        while let Some(callback) = self.due.pop_front() {
            let Ok(pending) = self.handles.callback(callback) else {
                continue; // Removed since it became due.
            };
            let data = if matches!(pending.wait, Wait::Value(_)) {
                pending.data.clone()
            } else {
                match self.handles.remove_callback(callback) {
                    Ok(pending) => pending.data,
                    Err(_) => continue,
                }
            };
            return Some(Delivery { callback, data });
        }
        None
    }
}
