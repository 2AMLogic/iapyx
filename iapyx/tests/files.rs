//! `iapyx::files`: the descriptors, the standard streams, `$fread` and the
//! formatted reader driven from the table. `file_differential.rs` compares
//! the values the calls return with the references.

#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::fs;
use std::io::{self, Cursor, Write};
use std::sync::{Arc, Mutex};

use iapyx::files::{FileTable, RangeProblem, Streams, EOF, STDERR, STDIN, STDOUT};
use iapyx::format::Context;
use iapyx::memfile::Memory;
use iapyx::scan::{Destination, Value};
use iapyx_value::{Sign, Vec4};
use scratch::Scratch;

/// A sink that keeps what it was given.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn table(scratch: &Scratch, input: &str) -> (FileTable, Log, Log) {
    let (output, error) = (Log::default(), Log::default());
    let table = FileTable::new(
        scratch.path(),
        Streams {
            input: Box::new(Cursor::new(input.as_bytes().to_vec())),
            output: Box::new(output.clone()),
            error: Box::new(error.clone()),
        },
    );
    (table, output, error)
}

fn open(scratch: &Scratch, name: &str, text: &[u8]) -> (FileTable, u32) {
    fs::write(scratch.path().join(name), text).unwrap();
    let mut files = table(scratch, "").0;
    let fd = files.fopen(name.as_bytes(), b"r");
    assert_ne!(fd, 0);
    (files, fd)
}

#[test]
fn descriptors_follow_the_layouts_of_the_standard() {
    let work = Scratch::new("iapyx-files", "layouts");
    let (mut files, ..) = table(&work, "");
    assert_eq!(
        (STDIN, STDOUT, STDERR),
        (0x8000_0000, 0x8000_0001, 0x8000_0002)
    );
    // A file descriptor has bit 31 and the lowest free number.
    assert_eq!(files.fopen(b"a", b"w"), 0x8000_0003);
    assert_eq!(files.fopen(b"b", b"w"), 0x8000_0004);
    files.fclose(0x8000_0003);
    assert_eq!(files.fopen(b"c", b"w"), 0x8000_0003);
    // A multichannel descriptor has one bit of 1 to 30, and there are 30.
    for bit in 1..=30 {
        assert_eq!(files.fopen_channel(format!("m{bit}").as_bytes()), 1 << bit);
    }
    assert_eq!(files.fopen_channel(b"m31"), 0);
    assert_eq!(files.error(0).unwrap().code, 24);
    files.fclose(1 << 7);
    assert_eq!(files.fopen_channel(b"again"), 1 << 7);
}

#[test]
fn a_multichannel_write_reaches_every_open_channel() {
    let work = Scratch::new("iapyx-files", "channels");
    let (mut files, output, error) = table(&work, "");
    let [one, two, three] = [b"one", b"two", b"six"].map(|name| files.fopen_channel(name));
    assert!(files.write(one | two | 1, b"both\n"));
    assert!(files.write(three, b"alone\n"));
    files.fclose(one);
    // The closed channel fails, and the open one still takes the bytes.
    assert!(!files.write(one | two, b"after\n"));
    assert_eq!(files.error(one).unwrap().message, "Bad file descriptor");
    files.flush(two | three);
    let read = |name| fs::read_to_string(work.path().join(name)).unwrap();
    assert_eq!(read("one"), "both\n");
    assert_eq!(read("two"), "both\nafter\n");
    assert_eq!(read("six"), "alone\n");
    assert_eq!(output.text(), "both\n");
    assert_eq!(error.text(), "");
}

#[test]
fn the_standard_streams_go_where_the_caller_says_and_stay_open() {
    let work = Scratch::new("iapyx-files", "standard");
    let (mut files, output, error) = table(&work, "17 tail\n");
    for fd in [STDIN, STDOUT, STDERR] {
        files.fclose(fd);
        assert_eq!(files.error(fd).unwrap().code, 9);
    }
    files.fclose(1);
    assert!(files.write(STDOUT, b"out "));
    assert!(files.write(1, b"channel"));
    assert!(files.write(STDERR, b"err"));
    files.flush_all();
    assert_eq!(output.text(), "out channel");
    assert_eq!(error.text(), "err");
    assert_eq!(files.fgetc(STDIN), i32::from(b'1'));
    assert_eq!(files.ungetc(i32::from(b'4'), STDIN), 0);
    assert_eq!(files.fgets(STDIN, 80), b"47 tail\n");
    assert_eq!(files.fgetc(STDIN), EOF);
    assert_eq!(files.feof(STDIN), 1);
    assert_eq!(files.ftell(STDIN), -1);
    assert_eq!(files.fseek(STDOUT, 0, 0), -1);
    assert!(!files.write(STDIN, b"x"));
    assert_eq!(files.fgetc(STDOUT), EOF);
}

#[test]
fn a_mode_or_a_name_that_is_none_opens_nothing() {
    let work = Scratch::new("iapyx-files", "modes");
    let (mut files, ..) = table(&work, "");
    for mode in [
        "w", "wb", "a", "ab", "r", "rb", "r+", "r+b", "rb+", "w+", "w+b", "wb+", "a+", "a+b", "ab+",
    ] {
        let fd = files.fopen(b"f", mode.as_bytes());
        assert_ne!(fd, 0, "{mode}");
        files.fclose(fd);
    }
    for mode in ["", "x", "rw", "br", "r++", "rbb"] {
        assert_eq!(files.fopen(b"f", mode.as_bytes()), 0, "{mode}");
        assert_eq!(files.error(0).unwrap().code, 22, "{mode}");
    }
    assert_eq!(files.fopen(b"", b"r"), 0);
    assert_eq!(files.fopen(b"absent", b"r"), 0);
    assert_eq!(files.error(0).unwrap().message, "No such file or directory");
    assert_eq!(files.fopen_channel(b"no/such/dir"), 0);
    // The padding of an integral variable is not part of the name.
    assert_ne!(files.fopen(b"\0\0f", b"\0r"), 0);
    assert_eq!(files.error(0), None);
}

#[test]
fn two_tables_resolve_paths_against_their_own_directories() {
    let work = [
        Scratch::new("iapyx-files", "lane0"),
        Scratch::new("iapyx-files", "lane1"),
    ];
    let cwd = std::env::current_dir().unwrap();
    let mut lanes: Vec<FileTable> = work.iter().map(|dir| table(dir, "").0).collect();
    let mut channels = Vec::new();
    let mut fds = Vec::new();
    for lane in &mut lanes {
        channels.push(lane.fopen_channel(b"log"));
        fds.push(lane.fopen(b"data", b"w+"));
    }
    // Neither table knows what the other has open.
    assert_eq!(channels, [2, 2]);
    assert_eq!(fds, [0x8000_0003; 2]);
    assert!(lanes[0].write(fds[0], b"zero"));
    assert!(lanes[1].write(fds[1], b"one"));
    lanes[0].fclose(fds[0]);
    assert_eq!(lanes[1].fseek(fds[1], 0, 0), 0);
    assert_eq!(lanes[1].fgets(fds[1], 16), b"one");
    drop(lanes);
    let read = |lane: usize| fs::read_to_string(work[lane].path().join("data")).unwrap();
    assert_eq!((read(0), read(1)), ("zero".to_owned(), "one".to_owned()));
    assert_eq!(std::env::current_dir().unwrap(), cwd);
}

#[test]
fn a_table_moves_to_the_thread_of_its_lane() {
    fn send<T: Send>() {}
    send::<FileTable>();
}

#[test]
fn reads_and_writes_of_one_stream_keep_one_position() {
    let work = Scratch::new("iapyx-files", "update");
    let (mut files, _) = open(&work, "f", b"abcdef");
    let fd = files.fopen(b"f", b"r+");
    assert_eq!(files.fgetc(fd), i32::from(b'a'));
    assert!(files.write(fd, b"XY"));
    assert_eq!(files.ftell(fd), 3);
    assert_eq!(files.fgetc(fd), i32::from(b'd'));
    files.fclose(fd);
    assert_eq!(fs::read(work.path().join("f")).unwrap(), b"aXYdef");
}

#[test]
fn a_file_longer_than_the_buffer_reads_back() {
    let work = Scratch::new("iapyx-files", "long");
    let (mut files, ..) = table(&work, "");
    let fd = files.fopen(b"f", b"w+");
    let text: Vec<u8> = (0..5000)
        .flat_map(|i| format!("{i}\n").into_bytes())
        .collect();
    assert!(files.write(fd, &text));
    assert_eq!(files.rewind(fd), 0);
    let mut back = Vec::new();
    loop {
        let line = files.fgets(fd, 64);
        if line.is_empty() {
            break;
        }
        back.extend(line);
    }
    assert_eq!(back, text);
    assert_eq!(files.ftell(fd), i32::try_from(text.len()).unwrap());
}

const INT: Destination = Destination::Integral {
    width: 32,
    sign: Sign::Signed,
    two_state: false,
};

fn number(value: u64) -> Value {
    Value::Bits(Vec4::from_u64(32, value))
}

#[test]
fn fscanf_and_fgets_take_turns_on_one_file() {
    let work = Scratch::new("iapyx-files", "scan");
    let (mut files, fd) = open(&work, "f", b"12 34\nrest of line\n56");
    let context = Context::default();
    let out = files.fscanf(fd, b"%d", &[INT], &context);
    assert_eq!(out.assignments, [(0, number(12))]);
    assert_eq!(files.fgets(fd, 80), b" 34\n");
    assert_eq!(files.fgets(fd, 80), b"rest of line\n");
    assert_eq!(files.fgetc(fd), i32::from(b'5'));
    assert_eq!(files.ungetc(i32::from(b'9'), fd), 0);
    let out = files.fscanf(fd, b"%d", &[INT], &context);
    assert_eq!(out.assignments, [(0, number(96))]);
    assert_eq!(files.feof(fd), 1);
    assert_eq!(files.fscanf(fd, b"%d", &[INT], &context).count, None);
}

#[test]
fn a_scan_leaves_what_it_did_not_match() {
    let work = Scratch::new("iapyx-files", "mismatch");
    let (mut files, fd) = open(&work, "f", b"ab");
    let context = Context::default();
    assert_eq!(files.ungetc(i32::from(b'z'), fd), 0);
    assert_eq!(files.ungetc(i32::from(b'='), fd), 0);
    // Consumes the two bytes pushed back and `a`, and not `b`.
    assert_eq!(files.fscanf(fd, b"=za%d", &[INT], &context).count, Some(0));
    assert_eq!(files.ftell(fd), 1);
    assert_eq!(files.feof(fd), 0);
    assert_eq!(files.fscanf(fd, b"b", &[], &context).count, Some(0));
    // The format ended with the file: nothing asked for a byte past it.
    assert_eq!(files.feof(fd), 0);
}

#[test]
fn a_field_across_the_pieces_a_scan_reads_is_read_whole() {
    // Every offset of a number, a real and white space around the sizes the
    // table reads in, the first and the doubled one.
    let work = Scratch::new("iapyx-files", "windows");
    let context = Context::default();
    for pad in (8170..8200).chain(16360..16392) {
        let text = format!("{}1234567 -2.5e+3 q", " ".repeat(pad));
        let (mut files, fd) = open(&work, "f", text.as_bytes());
        let out = files.fscanf(fd, b"%d %f %c", &[INT, Destination::Real, INT], &context);
        assert_eq!(
            out.assignments,
            [
                (0, number(1_234_567)),
                (1, Value::Real(-2500.0)),
                (2, number(u64::from(b'q'))),
            ],
            "{pad}"
        );
        assert_eq!(files.ftell(fd), i32::try_from(text.len()).unwrap(), "{pad}");
        assert_eq!(files.feof(fd), 0, "{pad}");
    }
}

/// An input that gives one byte a read, and must not be asked for more than
/// it was given to hold.
struct Trickle(&'static [u8]);

impl io::Read for Trickle {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let (&first, rest) = self.0.split_first().expect("a read that would wait");
        self.0 = rest;
        buffer[0] = first;
        Ok(1)
    }
}

#[test]
fn a_scan_of_the_standard_input_waits_only_for_what_it_needs() {
    let work = Scratch::new("iapyx-files", "interactive");
    let mut files = FileTable::new(
        work.path(),
        Streams {
            input: Box::new(Trickle(b"12\n")),
            output: Box::new(io::sink()),
            error: Box::new(io::sink()),
        },
    );
    let out = files.fscanf(STDIN, b"%d", &[INT], &Context::default());
    assert_eq!(out.assignments, [(0, number(12))]);
    assert_eq!(files.fgetc(STDIN), i32::from(b'\n'));
}

fn bytes(values: &[u64]) -> Vec<Vec4> {
    values.iter().map(|&v| Vec4::from_u64(8, v)).collect()
}

fn addresses(writes: &[(i64, Vec4)]) -> Vec<i64> {
    writes.iter().map(|&(address, _)| address).collect()
}

#[test]
fn fread_fills_a_vector_from_its_top_and_keeps_what_a_short_file_leaves() {
    let work = Scratch::new("iapyx-files", "vector");
    let (mut files, fd) = open(&work, "f", b"\x12\x34\x56\x78\x9a\xbc");
    let mut value = Vec4::unknown(32);
    assert_eq!(files.fread(fd, &mut value), 4);
    assert_eq!(value, Vec4::from_u64(32, 0x1234_5678));
    let mut value = Vec4::unknown(32);
    assert_eq!(files.fread(fd, &mut value), 2);
    let expected = format!("{:016b}{}", 0x9abc, "x".repeat(16));
    assert_eq!(value, Vec4::parse(&expected).unwrap());
    assert_eq!(files.feof(fd), 1);
    assert_eq!(files.fread(fd, &mut value), 0);
    assert_eq!(value, Vec4::parse(&expected).unwrap());

    // 12 bits take two bytes, and the top four bits of the first are dropped.
    assert_eq!(files.rewind(fd), 0);
    let mut value = Vec4::zero(12);
    assert_eq!(files.fread(fd, &mut value), 2);
    assert_eq!(value, Vec4::from_u64(12, 0x234));
}

#[test]
fn fread_loads_a_memory_upwards_in_either_direction_of_its_range() {
    let work = Scratch::new("iapyx-files", "memory");
    let (mut files, fd) = open(&work, "f", b"\x01\x02\x03\x04\x05\x06");
    let current = |_| Vec4::unknown(8);
    for range in [(2, 5), (5, 2)] {
        let memory = Memory {
            range,
            width: 8,
            two_state: false,
        };
        let mut load = |start, count| {
            assert_eq!(files.rewind(fd), 0);
            files.fread_memory(fd, &memory, start, count, current)
        };
        let all = load(None, None);
        assert_eq!((all.count, all.problem), (4, None));
        assert_eq!(addresses(&all.writes), [2, 3, 4, 5]);
        assert_eq!(
            all.writes.iter().map(|w| w.1.clone()).collect::<Vec<_>>(),
            bytes(&[1, 2, 3, 4])
        );
        let part = load(Some(3), Some(2));
        assert_eq!((part.count, addresses(&part.writes)), (2, vec![3, 4]));
        let tail = load(Some(4), None);
        assert_eq!((tail.count, addresses(&tail.writes)), (2, vec![4, 5]));
        let counted = load(None, Some(1));
        assert_eq!((counted.count, addresses(&counted.writes)), (1, vec![2]));
        let over = load(Some(5), Some(3));
        assert_eq!(over.problem, Some(RangeProblem::CountTooLarge));
        assert_eq!((over.count, addresses(&over.writes)), (1, vec![5]));
        for start in [1, 6] {
            let out = load(Some(start), None);
            assert_eq!(out.problem, Some(RangeProblem::StartOutOfRange));
            assert_eq!((out.count, out.writes.len()), (0, 0));
        }
        let negative = load(None, Some(-1));
        assert_eq!(negative.problem, Some(RangeProblem::NegativeCount));
        assert_eq!(load(None, Some(0)).count, 0);
    }
}

#[test]
fn fread_of_a_short_file_loads_the_part_of_an_element_it_has() {
    let work = Scratch::new("iapyx-files", "short");
    let (mut files, fd) = open(&work, "f", b"\x11\x22\x33");
    let memory = Memory {
        range: (0, 3),
        width: 16,
        two_state: false,
    };
    let out = files.fread_memory(fd, &memory, None, None, |address| {
        assert_eq!(address, 1);
        Vec4::from_u64(16, 0xeeee)
    });
    assert_eq!(out.count, 3);
    assert_eq!(
        out.writes,
        [
            (0, Vec4::from_u64(16, 0x1122)),
            (1, Vec4::from_u64(16, 0x33ee)),
        ]
    );
    assert_eq!(files.feof(fd), 1);
}
