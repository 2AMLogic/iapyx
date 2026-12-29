//! The extended VCD writer, checked by the tables of "Capturing Port Driver
//! Data" in the ModelSim User's Manual 10.1c (Tables 15-5 to 15-8 and 15-10,
//! Example 15-5), which documents the IEEE 1364-2005 format. The text of
//! IEEE 1800-2017 §21.7 was not opened, so its own tables are not cited.
//! The pinned references do not write the format, so nothing here is
//! differential.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::rc::Rc;

use iapyx::design::{Dim, Scale};
use iapyx::evcd::{Direction, Port, PortBit, Side, Writer};
use iapyx::vcd::Error;
use iapyx_value::{Bit, Drive, Strength};

fn port(name: &str, direction: Direction) -> Port<'_> {
    Port {
        scope: vec!["top", "dut"],
        name,
        direction,
        range: None,
    }
}

fn writer(ports: &[Port]) -> Writer<Vec<u8>> {
    Writer::new(Vec::new(), Scale::parse("1ns").unwrap(), ports).unwrap()
}

fn finish(writer: Writer<Vec<u8>>) -> String {
    String::from_utf8(writer.finish().unwrap()).unwrap()
}

fn side(value: char, zero: u8, one: u8) -> Option<Side> {
    let value = match value {
        '0' => Bit::Zero,
        '1' => Bit::One,
        'x' => Bit::X,
        'z' => Bit::Z,
        _ => panic!("not a bit: {value}"),
    };
    let level = |n| Strength::from_level(n).unwrap();
    Some(Side::new(value, Drive::new(level(zero), level(one))))
}

fn strong(value: char) -> Option<Side> {
    side(value, 6, 6)
}

fn several(value: char) -> Option<Side> {
    strong(value).map(|side| Side {
        several: true,
        ..side
    })
}

fn bit(outside: Option<Side>, inside: Option<Side>) -> PortBit {
    PortBit { outside, inside }
}

// The record the writer gives a scalar port driven as `value`.
fn record(direction: Direction, value: PortBit) -> String {
    let mut dump = writer(&[port("p", direction)]);
    dump.change(0, &[value]).unwrap();
    let text = finish(dump);
    let line = text.lines().find(|l| l.starts_with('p')).unwrap();
    line.strip_suffix(" <0").unwrap().to_string()
}

const DIRECTIONS: [Direction; 3] = [Direction::Input, Direction::Output, Direction::Inout];

#[test]
fn table_15_5_states_of_one_driven_side() {
    let cases = [
        // Input (testfixture)
        (bit(strong('0'), None), "pD 6 0"),
        (bit(strong('1'), None), "pU 0 6"),
        (bit(strong('x'), None), "pN 6 6"),
        (bit(strong('z'), None), "pZ 0 0"),
        (bit(several('0'), None), "pd 6 0"),
        (bit(several('1'), None), "pu 0 6"),
        // Output (dut)
        (bit(None, strong('0')), "pL 6 0"),
        (bit(None, strong('1')), "pH 0 6"),
        (bit(None, strong('x')), "pX 6 6"),
        (bit(None, strong('z')), "pT 0 0"),
        (bit(None, several('0')), "pl 6 0"),
        (bit(None, several('1')), "ph 0 6"),
    ];
    for (value, expected) in cases {
        for direction in DIRECTIONS {
            assert_eq!(record(direction, value), expected, "{value:?}");
        }
    }
    // A tri-stated second side leaves the state to the driven one.
    let value = bit(strong('1'), strong('z'));
    assert_eq!(record(Direction::Inout, value), "pU 0 6");
}

#[test]
fn table_15_6_states_of_two_sides() {
    let cases = [
        ('0', '0', "p0 6 0"),
        ('1', '1', "p1 0 6"),
        ('x', 'x', "p? 6 6"),
        ('0', '1', "pA 6 6"),
        ('0', 'x', "pa 6 6"),
        ('1', '0', "pB 6 6"),
        ('1', 'x', "pb 6 6"),
        ('x', '0', "pC 6 6"),
        ('x', '1', "pc 6 6"),
        ('z', 'z', "pf 0 0"),
    ];
    for (outside, inside, expected) in cases {
        for direction in DIRECTIONS {
            let value = bit(strong(outside), strong(inside));
            assert_eq!(record(direction, value), expected, "{outside} {inside}");
        }
    }
}

// Table 15-8 gives the tri-state of a port nothing drives by its direction;
// F is the unconnected input and output of Table 15-6.
#[test]
fn table_15_8_undriven_ports() {
    let states = ["pZ 0 0", "pT 0 0", "pF 0 0"];
    for (direction, expected) in DIRECTIONS.into_iter().zip(states) {
        assert_eq!(record(direction, PortBit::default()), expected);
    }
}

#[test]
fn table_15_7_every_strength_in_both_fields() {
    for level in 0..=7 {
        let low = record(Direction::Input, bit(side('0', level, 0), None));
        let high = record(Direction::Input, bit(side('1', 0, level), None));
        if level == 0 {
            // A value at highz drives nothing.
            assert_eq!((low.as_str(), high.as_str()), ("pZ 0 0", "pZ 0 0"));
        } else {
            assert_eq!(low, format!("pD {level} 0"));
            assert_eq!(high, format!("pU 0 {level}"));
        }
    }
    // An unknown with two different strengths keeps both.
    let value = bit(None, side('x', 3, 5));
    assert_eq!(record(Direction::Output, value), "pX 3 5");
}

// "Resolving Values": strengths 5 to 7 are strong and 1 to 4 weak, and a
// strong side hides a weak one, whatever the values.
#[test]
fn strength_ranges_resolve_two_sides() {
    for a in 1..=7u8 {
        for b in 1..=7u8 {
            let got = record(Direction::Inout, bit(side('1', 0, a), side('0', b, 0)));
            let expected = match (a >= 5, b >= 5) {
                (true, false) => format!("pU 0 {a}"),
                (false, true) => format!("pL {b} 0"),
                _ => format!("pB {b} {a}"),
            };
            assert_eq!(got, expected, "{a} {b}");
        }
    }
}

#[test]
fn example_15_5_with_the_driver_data_of_table_15_10() {
    let data = [
        (0, '0', '0', 7, 7),
        (100, '0', '0', 6, 7),
        (200, '0', '0', 5, 7),
        (300, '0', '0', 4, 7),
        (900, '1', '0', 6, 7),
        (27400, '1', '1', 5, 4),
        (27500, '1', '1', 4, 4),
        (27600, '1', '1', 3, 4),
    ];
    let mut dump = writer(&[port("p", Direction::Inout)]);
    for (time, outside, inside, a, b) in data {
        dump.time(time).unwrap();
        let value = bit(side(outside, a, a), side(inside, b, b));
        dump.change(0, &[value]).unwrap();
    }
    let text = finish(dump);
    let records: Vec<_> = text.lines().filter(|l| l.starts_with('p')).collect();
    assert_eq!(
        records,
        [
            "p0 7 0 <0",
            "p0 7 0 <0",
            "p0 7 0 <0",
            "pL 7 0 <0",
            "pB 7 6 <0",
            "pU 0 5 <0",
            "p1 0 4 <0",
            "p1 0 4 <0",
        ]
    );
}

// Time, section, then per port index its states and strengths.
type Step = (u64, Option<String>, BTreeMap<usize, [String; 3]>);

#[derive(Debug, PartialEq)]
struct Dump {
    // Path, size field and identifier of each `$var port`.
    ports: Vec<(String, String, String)>,
    steps: Vec<Step>,
    close: u64,
}

// Rebuild everything the format preserves.
fn read(text: &str) -> Dump {
    let mut dump = Dump {
        ports: Vec::new(),
        steps: Vec::new(),
        close: u64::MAX,
    };
    let mut scope = Vec::new();
    for line in text.lines() {
        let words: Vec<_> = line.split(' ').collect();
        match words.as_slice() {
            ["$scope", "module", name, "$end"] => scope.push(name.to_string()),
            ["$upscope", "$end"] => {
                scope.pop().unwrap();
            }
            ["$var", "port", size, id, name, "$end"] => {
                let path = format!("{}.{name}", scope.join("."));
                dump.ports.push((path, size.to_string(), id.to_string()));
            }
            ["$timescale" | "$enddefinitions" | "$comment", ..] | ["$end"] => {}
            ["$vcdclose", time, "$end"] => dump.close = time[1..].parse().unwrap(),
            [command] if command.starts_with('$') => {
                dump.steps.last_mut().unwrap().1 = Some(command.to_string());
            }
            [time] => {
                let time = time.strip_prefix('#').unwrap().parse().unwrap();
                dump.steps.push((time, None, BTreeMap::new()));
            }
            [states, zeros, ones, id] => {
                let states = states.strip_prefix('p').unwrap();
                let id = id.strip_prefix('<').unwrap().parse().unwrap();
                let fields = [states, zeros, ones].map(str::to_string);
                let old = dump.steps.last_mut().unwrap().2.insert(id, fields);
                assert_eq!(old, None, "two records of a port in one step");
            }
            _ => panic!("unexpected line: {line}"),
        }
    }
    dump
}

fn fields(states: &str, zeros: &str, ones: &str) -> [String; 3] {
    [states, zeros, ones].map(str::to_string)
}

fn vector<'a>() -> Vec<Port<'a>> {
    let mut bus = port("bus", Direction::Inout);
    bus.range = Some(Dim::new(3, 0));
    let mut other = port("a", Direction::Input);
    other.scope = vec!["top", "u2"];
    vec![port("a", Direction::Input), bus, other]
}

#[test]
fn the_file_rebuilds_ports_times_states_and_strengths() {
    let mut dump = writer(&vector());
    // Least significant bit first.
    let bus = [
        bit(side('0', 3, 3), None),
        bit(None, side('1', 5, 5)),
        bit(strong('0'), strong('1')),
        bit(None, None),
    ];
    dump.change(1, &bus).unwrap();
    dump.time(10).unwrap();
    // Several changes at one time give the last one.
    dump.change(0, &[bit(strong('0'), None)]).unwrap();
    dump.time(10).unwrap();
    dump.change(0, &[bit(strong('1'), None)]).unwrap();
    // A step at which nothing changed, then the end of the run.
    dump.time(20).unwrap();
    dump.time(30).unwrap();
    let got = read(&finish(dump));
    let owned = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    let expected = Dump {
        ports: vec![
            owned("top.dut.a", "1", "<0"),
            owned("top.dut.bus", "[3:0]", "<1"),
            owned("top.u2.a", "1", "<2"),
        ],
        steps: vec![
            (
                0,
                Some("$dumpports".into()),
                BTreeMap::from([
                    (0, fields("Z", "0", "0")),
                    (1, fields("FAHD", "0603", "0650")),
                    (2, fields("Z", "0", "0")),
                ]),
            ),
            (10, None, BTreeMap::from([(0, fields("U", "0", "6"))])),
            (20, None, BTreeMap::new()),
            (30, None, BTreeMap::new()),
        ],
        close: 30,
    };
    assert_eq!(got, expected);
}

#[test]
fn off_on_and_all_write_checkpoints() {
    let mut dump = writer(&vector());
    dump.time(1).unwrap();
    dump.dump_ports_on(); // already on
    dump.time(2).unwrap();
    dump.dump_ports_off();
    dump.time(3).unwrap();
    dump.change(0, &[bit(strong('1'), None)]).unwrap();
    dump.dump_ports_off(); // already off
    dump.dump_ports_all(); // ignored while off
    dump.time(4).unwrap();
    dump.dump_ports_on();
    dump.time(5).unwrap();
    dump.dump_ports_all();
    let got = read(&finish(dump));
    let sections: Vec<_> = got.steps.iter().map(|s| s.1.as_deref()).collect();
    assert_eq!(
        sections,
        [
            Some("$dumpports"),
            Some("$dumpportsoff"),
            None,
            Some("$dumpportson"),
            Some("$dumpportsall"),
        ]
    );
    let off = &got.steps[1].2;
    assert_eq!(off[&0], fields("X", "6", "6"));
    assert_eq!(off[&1], fields("XXXX", "6666", "6666"));
    assert!(got.steps[2].2.is_empty());
    for step in &got.steps[3..] {
        assert_eq!(step.2.len(), 3);
        assert_eq!(step.2[&0], fields("U", "0", "6"));
    }
}

#[test]
fn limit_stops_the_dump_with_a_comment() {
    let run = |limit: Option<u64>| {
        let mut dump = writer(&[port("a", Direction::Input)]);
        if let Some(bytes) = limit {
            dump.dump_ports_limit(bytes);
        }
        for time in 0..4 {
            dump.time(time).unwrap();
            let value = if time % 2 == 0 { '0' } else { '1' };
            dump.change(0, &[bit(strong(value), None)]).unwrap();
        }
        finish(dump)
    };
    let full = run(None);
    let second = full.find("#2\n").unwrap();
    // A file may reach the limit exactly; the next step does not fit.
    let cut = run(Some(second as u64));
    assert_eq!(
        cut,
        format!(
            "{}$comment dump limit reached $end\n$vcdclose #3 $end\n",
            &full[..second]
        )
    );
    assert_eq!(run(Some(full.len() as u64)), full);
}

// Shows what has been flushed and fails on request.
struct Sink {
    pending: usize,
    flushed: Rc<Cell<usize>>,
    fail: Rc<Cell<bool>>,
}

impl Write for Sink {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.fail.get() {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.pending += buffer.len();
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushed.set(self.pending);
        Ok(())
    }
}

#[test]
fn flush_reaches_the_sink_and_errors_are_kept() {
    let (flushed, fail) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)));
    let sink = Sink {
        pending: 0,
        flushed: flushed.clone(),
        fail: fail.clone(),
    };
    let ports = [port("a", Direction::Input)];
    let mut dump = Writer::new(sink, Scale::parse("1ns").unwrap(), &ports).unwrap();
    dump.dump_ports_flush().unwrap();
    let header = flushed.get();
    assert!(header > 0);
    dump.time(0).unwrap();
    dump.time(1).unwrap();
    assert_eq!(flushed.get(), header);
    dump.dump_ports_flush().unwrap();
    assert!(flushed.get() > header);
    fail.set(true);
    dump.change(0, &[PortBit::default()]).unwrap();
    assert!(matches!(dump.time(2), Err(Error::Io(_))));
    fail.set(false);
    assert!(matches!(dump.dump_ports_flush(), Err(Error::Io(_))));
    assert!(matches!(dump.finish(), Err(Error::Io(_))));
}

#[test]
fn bad_declarations_and_changes_are_refused() {
    let new = |ports: &[Port]| Writer::new(Vec::new(), Scale::parse("1ns").unwrap(), ports);
    let twice = [port("a", Direction::Input), port("a", Direction::Input)];
    assert!(matches!(new(&twice), Err(Error::Declaration(1))));
    let spaced = [port("a b", Direction::Input)];
    assert!(matches!(new(&spaced), Err(Error::Declaration(0))));
    let mut dump = writer(&vector());
    let one = [PortBit::default()];
    assert!(matches!(dump.change(3, &one), Err(Error::Undeclared(3))));
    assert!(matches!(
        dump.change(1, &one),
        Err(Error::Width {
            signal: 1,
            expected: 4,
            actual: 1
        })
    ));
    dump.time(5).unwrap();
    assert!(matches!(dump.time(4), Err(Error::Backwards { .. })));
}
