//! The VPI handle table and callback registry (`iapyx::vpi::handles` and
//! `iapyx::vpi::callbacks`), driven by a synthetic sequence of points.

mod common;

use common::read;
use iapyx::design::SourceUnit;
use iapyx::elab::{elaborate, SourceFile};
use iapyx::vpi::callbacks::{DriveError, Point, RegisterError, Registry, Removal, Trigger};
use iapyx::vpi::handles::{HandleError, Kind, Token};
use iapyx::vpi::{Handle, Items, Lookup, ObjectType, Relation};
use std::sync::Arc;

type Reg = Registry<&'static str>;

/// Runs `test` with the lookup of a module with two nets.
fn with_design(test: impl FnOnce(&Lookup)) {
    let text = "module top; reg a; reg b; endmodule\n";
    let unit = SourceUnit::file("top.v", Arc::from(text));
    let source = SourceFile::with_source(iapyx_syntax::parse(text), unit);
    let elaborated = elaborate(vec![source], None);
    test(&Lookup::new(&elaborated.design));
}

fn regs(lookup: &Lookup) -> Items {
    let top = lookup.find(None, "top");
    lookup.iterate(top, Relation::Type(ObjectType::Reg))
}

fn object(registry: &mut Reg, lookup: &Lookup, name: &str) -> (Handle, Token) {
    let handle = lookup.find(None, name).unwrap();
    (handle, registry.handles_mut().object(handle))
}

fn add(registry: &mut Reg, trigger: Trigger, label: &'static str) -> Token {
    registry.register(trigger, label).unwrap()
}

fn drain(registry: &mut Reg) -> Vec<&'static str> {
    std::iter::from_fn(|| registry.next_due())
        .map(|delivery| delivery.data)
        .collect()
}

fn reach(registry: &mut Reg, point: Point) -> Vec<&'static str> {
    registry.enter(point).unwrap();
    drain(registry)
}

fn advance(registry: &mut Reg, time: u64) -> Vec<&'static str> {
    registry.advance(time).unwrap();
    drain(registry)
}

/// One registration of each reason but the value change.
const POINTS: [(Trigger, Point); 4] = [
    (Trigger::StartOfSimulation, Point::StartOfSimulation),
    (Trigger::ReadWriteSynch, Point::ReadWriteSynch),
    (Trigger::ReadOnlySynch, Point::ReadOnlySynch),
    (Trigger::EndOfSimulation, Point::EndOfSimulation),
];

#[test]
fn object_handles_outlive_scans_removals_and_iterators() {
    with_design(|lookup| {
        let mut registry = Reg::new();
        let (a, held) = object(&mut registry, lookup, "top.a");
        let table = registry.handles_mut();
        let iterator = table.iterate(regs(lookup)).unwrap();
        assert_eq!(table.scan(iterator), Ok(Some(held)));
        let b = table.scan(iterator).unwrap().unwrap();
        assert_ne!(b, held);
        assert_eq!(table.scan(iterator), Ok(None));
        assert_eq!(table.scan(iterator), Err(HandleError::Freed));
        assert_eq!(table.free(iterator), Err(HandleError::Freed));

        let abandoned = table.iterate(regs(lookup)).unwrap();
        assert_ne!(abandoned, iterator, "reused storage, new handle");
        assert_eq!(table.scan(iterator), Err(HandleError::Freed));
        assert_eq!(table.free(abandoned), Ok(()));
        assert_eq!(table.scan(abandoned), Err(HandleError::Freed));

        let callback = add(&mut registry, Trigger::ValueChange(held), "value");
        registry.remove(callback).unwrap();
        assert_eq!(registry.handles_mut().free(held), Ok(()));
        assert_eq!(registry.handles().resolve(held), Ok(a));
        assert_eq!(registry.handles_mut().object(a), held);
    });
}

#[test]
fn an_empty_iteration_has_no_handle() {
    with_design(|lookup| {
        let nets = lookup.iterate(lookup.find(None, "top"), Relation::Type(ObjectType::Net));
        assert_eq!(Reg::new().handles_mut().iterate(nets), None);
    });
}

#[test]
fn a_handle_of_the_wrong_kind_or_of_nothing_is_a_typed_result() {
    with_design(|lookup| {
        let mut registry = Reg::new();
        let (_, object) = object(&mut registry, lookup, "top.a");
        let iterator = registry.handles_mut().iterate(regs(lookup)).unwrap();
        let callback = add(&mut registry, Trigger::ReadOnlySynch, "r");
        // W17: a callback handle is no object handle.
        assert_ne!(callback, object);

        let table = registry.handles_mut();
        let wrong = HandleError::WrongKind;
        assert_eq!(table.resolve(callback), Err(wrong(Kind::Callback)));
        assert_eq!(table.resolve(iterator), Err(wrong(Kind::Iterator)));
        assert_eq!(table.scan(object), Err(wrong(Kind::Object)));
        assert_eq!(table.scan(callback), Err(wrong(Kind::Callback)));
        assert_eq!(table.free(callback), Err(wrong(Kind::Callback)));
        assert_eq!(registry.remove(object), Err(wrong(Kind::Object)));
        assert_eq!(registry.remove(iterator), Err(wrong(Kind::Iterator)));

        for bits in [
            0,
            1,
            u64::MAX,
            object.to_bits() + 99,
            callback.to_bits() + 99,
        ] {
            let token = Token::from_bits(bits);
            assert!(registry.handles().resolve(token).is_err(), "{bits:#x}");
            assert!(registry.handles_mut().scan(token).is_err(), "{bits:#x}");
            assert!(registry.remove(token).is_err(), "{bits:#x}");
        }
        assert_eq!(
            registry.register(Trigger::ValueChange(callback), "v"),
            Err(RegisterError::Handle(wrong(Kind::Callback)))
        );
        let top = registry
            .handles_mut()
            .object(lookup.find(None, "top").unwrap());
        assert_eq!(
            registry.register(Trigger::ValueChange(top), "v"),
            Err(RegisterError::NoValue)
        );
    });
}

#[test]
fn ties_are_delivered_in_registration_order() {
    with_design(|lookup| {
        let mut registry = Reg::new();
        let (a, held) = object(&mut registry, lookup, "top.a");
        let triggers = POINTS.map(|(trigger, _)| trigger);
        let others = [
            Trigger::AfterDelay(3),
            Trigger::NextSimTime,
            Trigger::ValueChange(held),
        ];
        for trigger in triggers.into_iter().chain(others) {
            // The slot the second reuses is older than the first's.
            let gone = add(&mut registry, trigger, "gone");
            add(&mut registry, trigger, "first");
            registry.remove(gone).unwrap();
            add(&mut registry, trigger, "second");
        }
        let both = ["first", "second"];
        assert_eq!(reach(&mut registry, Point::StartOfSimulation), both);
        registry.value_changed(a);
        assert_eq!(drain(&mut registry), both);
        assert_eq!(reach(&mut registry, Point::ReadWriteSynch), both);
        assert_eq!(reach(&mut registry, Point::ReadOnlySynch), both);
        assert_eq!(advance(&mut registry, 3), both);
        assert_eq!(reach(&mut registry, Point::AfterDelay), both);
        assert_eq!(reach(&mut registry, Point::EndOfSimulation), both);
    });
}

#[test]
fn one_shots_are_delivered_once_and_value_changes_until_removed() {
    with_design(|lookup| {
        let mut registry = Reg::new();
        let (a, held) = object(&mut registry, lookup, "top.a");
        let (b, _) = object(&mut registry, lookup, "top.b");
        let edge = add(&mut registry, Trigger::ValueChange(held), "edge");
        for (trigger, point) in POINTS {
            add(&mut registry, trigger, "once");
            if point != Point::EndOfSimulation {
                assert_eq!(reach(&mut registry, point), ["once"]);
                assert!(!registry.is_pending(point));
            }
        }
        assert_eq!(reach(&mut registry, Point::EndOfSimulation), ["once"]);
        assert!(reach(&mut registry, Point::EndOfSimulation).is_empty());

        for _ in 0..3 {
            registry.value_changed(a);
            assert_eq!(drain(&mut registry), ["edge"]);
        }
        registry.value_changed(b);
        assert!(drain(&mut registry).is_empty());

        // W6: removed from inside its own delivery.
        registry.value_changed(a);
        registry.value_changed(a);
        let delivery = registry.next_due().unwrap();
        assert_eq!(delivery.callback, edge);
        assert_eq!(registry.remove(edge), Ok(Removal::Removed));
        assert!(drain(&mut registry).is_empty());
        registry.value_changed(a);
        assert!(drain(&mut registry).is_empty());
    });
}

#[test]
fn an_earlier_callback_of_the_same_time_can_remove_a_later_one() {
    let mut registry = Reg::new();
    add(&mut registry, Trigger::AfterDelay(5), "first");
    let same_point = add(&mut registry, Trigger::AfterDelay(5), "same point");
    let later_point = add(&mut registry, Trigger::ReadOnlySynch, "later point");
    add(&mut registry, Trigger::AfterDelay(5), "kept");
    registry.advance(5).unwrap();
    registry.enter(Point::AfterDelay).unwrap();
    assert_eq!(registry.next_due().unwrap().data, "first");
    assert_eq!(registry.remove(same_point), Ok(Removal::Removed));
    assert_eq!(registry.remove(later_point), Ok(Removal::Removed));
    assert_eq!(drain(&mut registry), ["kept"]);
    assert!(reach(&mut registry, Point::ReadOnlySynch).is_empty());
}

#[test]
fn removing_a_fired_or_removed_callback_changes_nothing() {
    let mut registry = Reg::new();
    let fired = add(&mut registry, Trigger::ReadWriteSynch, "fired");
    assert_eq!(reach(&mut registry, Point::ReadWriteSynch), ["fired"]);
    // Takes the storage of the fired one.
    let next = add(&mut registry, Trigger::ReadWriteSynch, "next");
    assert_ne!(next, fired);
    // W7: cocotb's Verilator build removes every one-shot after it fires.
    assert_eq!(registry.remove(fired), Ok(Removal::NotPending));
    assert_eq!(registry.remove(fired), Ok(Removal::NotPending));
    assert_eq!(reach(&mut registry, Point::ReadWriteSynch), ["next"]);

    let removed = add(&mut registry, Trigger::AfterDelay(1), "removed");
    assert_eq!(registry.remove(removed), Ok(Removal::Removed));
    add(&mut registry, Trigger::AfterDelay(1), "other");
    assert_eq!(registry.remove(removed), Ok(Removal::NotPending));
    registry.advance(1).unwrap();
    assert_eq!(reach(&mut registry, Point::AfterDelay), ["other"]);
}

#[test]
fn delays_are_64_bit_and_end_in_time_order() {
    let mut registry = Reg::new();
    let word = 1u64 << 32;
    add(&mut registry, Trigger::AfterDelay(word + 1), "above");
    add(&mut registry, Trigger::AfterDelay(word - 1), "below");
    add(&mut registry, Trigger::AfterDelay(1), "low half of above");
    assert_eq!(registry.advance(2), Err(DriveError::Time));
    for (time, label) in [
        (1, "low half of above"),
        (word - 1, "below"),
        (word + 1, "above"),
    ] {
        assert_eq!(registry.next_deadline(), Some(time));
        registry.advance(time).unwrap();
        assert_eq!(reach(&mut registry, Point::AfterDelay), [label]);
    }
    assert_eq!(registry.advance(word + 1), Err(DriveError::Time));

    let never = add(&mut registry, Trigger::AfterDelay(u64::MAX), "never");
    assert_eq!(registry.next_deadline(), None);
    add(
        &mut registry,
        Trigger::AfterDelay(u64::MAX - word - 1),
        "last",
    );
    registry.advance(u64::MAX).unwrap();
    assert_eq!(reach(&mut registry, Point::AfterDelay), ["last"]);
    assert_eq!(registry.remove(never), Ok(Removal::Removed));
}

#[test]
fn the_read_only_phase_refuses_work_at_the_current_time() {
    let mut registry = Reg::new();
    add(&mut registry, Trigger::ReadOnlySynch, "ro");
    assert!(registry.writes_allowed());
    registry.enter(Point::ReadOnlySynch).unwrap();
    assert!(!registry.writes_allowed());
    for trigger in [Trigger::ReadWriteSynch, Trigger::AfterDelay(0)] {
        assert_eq!(
            registry.register(trigger, "no"),
            Err(RegisterError::ReadOnlyPhase)
        );
    }
    add(&mut registry, Trigger::ReadOnlySynch, "ro again");
    add(&mut registry, Trigger::NextSimTime, "next");
    add(&mut registry, Trigger::AfterDelay(1), "later");
    assert_eq!(drain(&mut registry), ["ro"]);
    assert_eq!(
        registry.enter(Point::ReadWriteSynch),
        Err(DriveError::ReadOnlyPhase)
    );
    assert_eq!(
        registry.enter(Point::AfterDelay),
        Err(DriveError::ReadOnlyPhase)
    );
    assert_eq!(reach(&mut registry, Point::ReadOnlySynch), ["ro again"]);
    assert!(!registry.writes_allowed());
    assert_eq!(advance(&mut registry, 1), ["next"]);
    assert!(registry.writes_allowed());
}

#[test]
fn a_step_is_not_closed_while_work_waits_in_it() {
    let mut registry = Reg::new();
    add(&mut registry, Trigger::ReadWriteSynch, "rw");
    assert_eq!(
        registry.enter(Point::ReadOnlySynch),
        Err(DriveError::PendingWork)
    );
    registry.enter(Point::ReadWriteSynch).unwrap();
    assert_eq!(
        registry.enter(Point::AfterDelay),
        Err(DriveError::Undelivered)
    );
    assert_eq!(registry.advance(1), Err(DriveError::Undelivered));
    // A read-write callback leads back to work at the same time.
    add(&mut registry, Trigger::AfterDelay(0), "zero");
    assert_eq!(drain(&mut registry), ["rw"]);
    assert_eq!(
        registry.enter(Point::ReadOnlySynch),
        Err(DriveError::PendingWork)
    );
    assert_eq!(registry.advance(1), Err(DriveError::Time));
    assert!(registry.is_pending(Point::AfterDelay));
    assert_eq!(reach(&mut registry, Point::AfterDelay), ["zero"]);
    assert!(reach(&mut registry, Point::ReadOnlySynch).is_empty());
}

#[test]
fn end_of_simulation_is_delivered_unless_removed() {
    let mut registry = Reg::new();
    let removed = add(&mut registry, Trigger::EndOfSimulation, "removed");
    add(&mut registry, Trigger::EndOfSimulation, "end");
    add(&mut registry, Trigger::NextSimTime, "next");
    registry.remove(removed).unwrap();
    // The queue is empty: a cbNextSimTime makes no step.
    assert_eq!(registry.next_deadline(), None);
    assert_eq!(reach(&mut registry, Point::EndOfSimulation), ["end"]);

    // A finish in the middle of a delivery drops the rest of it.
    add(&mut registry, Trigger::ReadWriteSynch, "finish");
    add(&mut registry, Trigger::ReadWriteSynch, "dropped");
    add(&mut registry, Trigger::EndOfSimulation, "end");
    registry.enter(Point::ReadWriteSynch).unwrap();
    assert_eq!(registry.next_due().unwrap().data, "finish");
    assert_eq!(reach(&mut registry, Point::EndOfSimulation), ["end"]);
}

/// The registry driven as `tools/vpi-order/probe.c` drives the references,
/// with what each callback of the probe registers.
fn replay() -> Vec<String> {
    let mut lines = Vec::new();
    with_design(|lookup| {
        let mut registry = Reg::new();
        let (a, held) = object(&mut registry, lookup, "top.a");
        for label in ["start1", "start2"] {
            add(&mut registry, Trigger::StartOfSimulation, label);
        }
        for label in ["end1", "end2"] {
            add(&mut registry, Trigger::EndOfSimulation, label);
        }
        let run = |registry: &mut Reg, lines: &mut Vec<String>| {
            while let Some(delivery) = registry.next_due() {
                let label = delivery.data;
                lines.push(format!("{} {label}", registry.time()));
                use Trigger::{AfterDelay, NextSimTime, ReadOnlySynch, ReadWriteSynch};
                let then: &[(Trigger, &'static str)] = match label {
                    "start1" => &[
                        (Trigger::ValueChange(held), "value1"),
                        (Trigger::ValueChange(held), "value2"),
                        (AfterDelay(5), "after5"),
                        (ReadOnlySynch, "readonly1"),
                        (ReadOnlySynch, "readonly2"),
                        (ReadWriteSynch, "readwrite1"),
                        (ReadWriteSynch, "readwrite2"),
                    ],
                    "after5" => &[
                        (AfterDelay(5), "delay-first"),
                        (NextSimTime, "next-second"),
                        (NextSimTime, "next-third"),
                        (AfterDelay(5), "delay-fourth"),
                    ],
                    "delay-first" => &[
                        (AfterDelay(0), "zero-from-start"),
                        (ReadWriteSynch, "readwrite-from-start"),
                        (ReadOnlySynch, "readonly-from-start"),
                        (NextSimTime, "next-from-start"),
                    ],
                    "readwrite-from-start" => &[
                        (ReadWriteSynch, "readwrite-from-readwrite"),
                        (AfterDelay(0), "zero-from-readwrite"),
                    ],
                    "readonly-from-start" => &[
                        (ReadOnlySynch, "readonly-from-readonly"),
                        (NextSimTime, "next-from-readonly"),
                    ],
                    _ => &[],
                };
                for &(trigger, label) in then {
                    add(registry, trigger, label);
                }
            }
        };
        registry.enter(Point::StartOfSimulation).unwrap();
        run(&mut registry, &mut lines);
        // The design of the probe changes `a` at these times.
        let mut changes = vec![0, 5, 10, 20];
        loop {
            let mut changed = changes.first() == Some(&registry.time());
            loop {
                registry.enter(Point::AfterDelay).unwrap();
                run(&mut registry, &mut lines);
                if std::mem::take(&mut changed) {
                    changes.remove(0);
                    registry.value_changed(a);
                    run(&mut registry, &mut lines);
                }
                if !registry.is_pending(Point::AfterDelay) {
                    registry.enter(Point::ReadWriteSynch).unwrap();
                    run(&mut registry, &mut lines);
                }
                if !registry.is_pending(Point::AfterDelay)
                    && !registry.is_pending(Point::ReadWriteSynch)
                {
                    break;
                }
            }
            loop {
                registry.enter(Point::ReadOnlySynch).unwrap();
                run(&mut registry, &mut lines);
                if !registry.is_pending(Point::ReadOnlySynch) {
                    break;
                }
            }
            let next = registry.next_deadline().into_iter();
            let Some(time) = next.chain(changes.first().copied()).min() else {
                break;
            };
            registry.advance(time).unwrap();
            run(&mut registry, &mut lines);
        }
        registry.enter(Point::EndOfSimulation).unwrap();
        run(&mut registry, &mut lines);
    });
    lines
}

#[test]
fn the_probe_replays_as_icarus_records_it_but_for_the_ties() {
    let mut expected: Vec<String> = read("tools/vpi-order/data/icarus-order.txt")
        .lines()
        .filter(|line| !line.starts_with("exit "))
        .map(str::to_owned)
        .collect();
    // The ties Icarus Verilog delivers in reverse (`docs/vpi.md`).
    for (earlier, later) in [
        ("start1", "start2"),
        ("value1", "value2"),
        ("next-second", "next-third"),
        ("next-from-start", "next-from-readonly"),
        ("end1", "end2"),
    ] {
        for index in 1..expected.len() {
            if expected[index - 1].ends_with(later) && expected[index].ends_with(earlier) {
                expected.swap(index - 1, index);
            }
        }
    }
    assert_eq!(replay(), expected);
}

#[test]
fn words_parts_and_bits_have_handles_and_value_changes() {
    let text = read("tools/vpi-index/top.v");
    let tree = iapyx_syntax::Language::SystemVerilog.parse(&text);
    let source = SourceFile::with_source(tree, SourceUnit::file("top.v", Arc::from(text)));
    let elaborated = elaborate(vec![source], None);
    let lookup = Lookup::new(&elaborated.design);
    let top = lookup.find(None, "top");
    let relative = |name| lookup.find(top, name).unwrap();
    let grid = relative("grid");
    let word = lookup.multi_index(grid, &[1, 0]).unwrap();
    let bit = lookup.index(word, 0).unwrap();

    // Register by full name and deliver through another lookup route. The
    // grid slice, word and bit have the same flat offset at different depths.
    let selections = [
        ("top.grid[1][0]", lookup.parent(bit).unwrap()),
        ("top.grid[1][0][1:0]", relative("grid[1][0][1:0]")),
        ("top.grid[1][0][0]", bit),
        (
            "top.packed2[0]",
            lookup.index(relative("packed2"), 0).unwrap(),
        ),
        ("top.wbus[5:2]", relative("wbus[5:2]")),
        ("top.wbus[0]", lookup.index(relative("wbus"), 0).unwrap()),
    ];
    let mut registry = Reg::new();
    let held = selections.map(|(name, changed)| {
        let (_, token) = object(&mut registry, &lookup, name);
        assert_eq!(registry.handles().resolve(token), Ok(changed), "{name}");
        assert_eq!(registry.handles_mut().object(changed), token, "{name}");
        let callback = add(&mut registry, Trigger::ValueChange(token), name);
        (name, changed, callback)
    });
    for (name, changed, callback) in held {
        registry.value_changed(changed);
        assert_eq!(drain(&mut registry), [name]);
        assert_eq!(registry.remove(callback), Ok(Removal::Removed));
        registry.value_changed(changed);
        assert!(drain(&mut registry).is_empty());
    }

    // A slice of an array and a range hold no value.
    let slice = lookup.index(grid, 1).unwrap();
    let range = lookup.iterate(Some(word), Relation::Range).next().unwrap();
    for handle in [slice, range] {
        let token = registry.handles_mut().object(handle);
        assert_eq!(registry.handles().resolve(token), Ok(handle));
        assert_eq!(
            registry.register(Trigger::ValueChange(token), "v"),
            Err(RegisterError::NoValue)
        );
    }
}
