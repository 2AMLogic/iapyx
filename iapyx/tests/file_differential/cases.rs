//! The cases of `file_differential.rs`: each is the statements of a
//! testbench and the same calls on a [`FileTable`]. Both print one line for
//! each result, and the lines are compared.
//!
//! `@` in the statements stands for the name of the case's own file, which
//! starts with `input`. A call with a side effect has a statement of its own,
//! as the order in which the arguments of `$display` are evaluated is not
//! fixed.

use std::fmt::Write as _;

use iapyx::files::{FileTable, STDOUT};
use iapyx::format::Context;
use iapyx::memfile::Memory;
use iapyx::scan::{Destination, Value};
use iapyx_value::{Sign, Vec4};

pub struct Case {
    pub name: &'static str,
    pub input: &'static str,
    pub verilog: &'static str,
    pub ours: fn(&mut FileTable, &[u8], &mut Vec<String>),
    pub icarus: &'static [(usize, &'static str)],
    pub verilator: Verilator,
}

pub enum Verilator {
    /// The lines Verilator prints otherwise, by their index.
    Differs(&'static [(usize, &'static str)]),
    /// Left out of its testbench, and why.
    LeftOut(&'static str),
}

macro_rules! out {
    ($lines:ident, $($format:tt)*) => {
        $lines.push(format!($($format)*))
    };
}

/// `$ferror` as the testbench prints it: the code and the description.
fn ferror(files: &FileTable, fd: u32) -> String {
    files.error(fd).map_or_else(
        || "0 []".to_owned(),
        |f| format!("{} [{}]", f.code, f.message),
    )
}

/// `$fgets` into a variable of `width` bits that held `z` characters, printed
/// with `%h`.
fn gets(files: &mut FileTable, fd: u32, width: u32, lines: &mut Vec<String>) {
    let bytes = files.fgets(fd, width as usize / 8);
    let digits = width.div_ceil(4) as usize;
    let text = if bytes.is_empty() {
        "7a".repeat(width as usize / 8)
    } else {
        bytes.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
    };
    let feof = files.feof(fd);
    let tell = files.ftell(fd);
    out!(
        lines,
        "gets {} {text:0>digits$} eof {feof} tell {tell}",
        bytes.len()
    );
}

/// The statements of [`gets`] on the 40 bits of `s`.
macro_rules! gets {
    () => {
        "s = \"zzzzz\"; r = $fgets(s, fd); a = $feof(fd); b = $ftell(fd);
         $display(\"R gets %0d %h eof %0d tell %0d\", r, s, a, b);\n"
    };
}

/// A preload of `mem`, a `$fread` and every word.
macro_rules! load {
    ($mem:literal, $call:literal) => {
        concat!(
            "r = $fseek(fd, 0, 0); for (i = 1; i <= 6; i = i + 1) ",
            $mem,
            "[i] = 8'hee; r = $fread(",
            $call,
            "); a = $ftell(fd); $write(\"R %0d tell %0d:\", r, a); ",
            "for (i = 1; i <= 6; i = i + 1) $write(\" %h\", ",
            $mem,
            "[i]); $display;\n"
        )
    };
}

fn load(
    files: &mut FileTable,
    fd: u32,
    range: (i64, i64),
    start: Option<i64>,
    count: Option<i64>,
    lines: &mut Vec<String>,
) {
    files.fseek(fd, 0, 0);
    let memory = Memory {
        range,
        width: 8,
        two_state: false,
    };
    let mut words = [0xee_u64; 6];
    let out = files.fread_memory(fd, &memory, start, count, |_| Vec4::from_u64(8, 0xee));
    for (address, value) in out.writes {
        words[usize::try_from(address - 1).unwrap()] = value.to_u64().unwrap();
    }
    let words: String = words.iter().map(|word| format!(" {word:02x}")).collect();
    out!(lines, "{} tell {}:{words}", out.count, files.ftell(fd));
}

fn scan_int(files: &mut FileTable, fd: u32, lines: &mut Vec<String>) {
    let destination = Destination::Integral {
        width: 32,
        sign: Sign::Signed,
        two_state: false,
    };
    let out = files.fscanf(fd, b"%d", &[destination], &Context::default());
    let value = match out.assignments.first() {
        Some((_, Value::Bits(bits))) => bits.to_u64().unwrap(),
        _ => 7,
    };
    let count = out.count.map_or(-1, |count| count as i64);
    let feof = files.feof(fd);
    let tell = files.ftell(fd);
    out!(lines, "scan {count} {value} eof {feof} tell {tell}");
}

/// The statements of [`scan_int`], with `v` set to 7 before the call.
macro_rules! scan_int {
    () => {
        "v = 7; r = $fscanf(fd, \"%d\", v); a = $feof(fd); b = $ftell(fd);
         $display(\"R scan %0d %0d eof %0d tell %0d\", r, v, a, b);\n"
    };
}

pub fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "a missing file",
            input: "",
            verilog: "fd = $fopen(\"absent\", \"r\"); r = $ferror(fd, msg);
                $display(\"R open %0d ferror %0d [%0s]\", fd, r, msg);
                a = $fgetc(fd); $display(\"R getc %0d\", a);
                s = \"zzzzz\"; r = $fgets(s, fd); $display(\"R gets %0d %h\", r, s);
                a = $ftell(fd); b = $fseek(fd, 0, 0); $display(\"R tell %0d seek %0d\", a, b);
                a = $feof(fd); $display(\"R eof %0d\", a);
                r = $fopen(\"absent\"); $display(\"R reads %0d\", r != 0); $fclose(r);
                r = $fopen(\"no/such\", \"w\"); $display(\"R nodir %0d\", r);",
            ours: |files, _, lines| {
                let fd = files.fopen(b"absent", b"r");
                out!(lines, "open {fd} ferror {}", ferror(files, fd));
                out!(lines, "getc {}", files.fgetc(fd));
                out!(lines, "gets {} 7a7a7a7a7a", files.fgets(fd, 5).len());
                let tell = files.ftell(fd);
                out!(lines, "tell {tell} seek {}", files.fseek(fd, 0, 0));
                out!(lines, "eof {}", files.feof(fd));
                // Without a mode the file is opened for writing, and made.
                let mcd = files.fopen_channel(b"absent");
                out!(lines, "reads {}", i32::from(mcd != 0));
                files.fclose(mcd);
                out!(lines, "nodir {}", files.fopen(b"no/such", b"w"));
            },
            icarus: &[],
            verilator: Verilator::Differs(&[(0, "open 0 ferror 2 [No ]"), (4, "eof 1")]),
        },
        Case {
            name: "lines up to the end of the file",
            input: "ab\ncdefgh",
            verilog: concat!(
                "fd = $fopen(\"@\", \"r\"); $display(\"R fd %h\", fd);\n",
                gets!(),
                gets!(),
                gets!(),
                gets!(),
                "r = $ferror(fd, msg); $display(\"R ferror %0d [%0s]\", r, msg);
                a = $fgetc(fd); b = $feof(fd); $display(\"R getc %0d eof %0d\", a, b);
                $fclose(fd);"
            ),
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                out!(lines, "fd {fd:08x}");
                for _ in 0..4 {
                    gets(files, fd, 40, lines);
                }
                out!(lines, "ferror {}", ferror(files, fd));
                let got = files.fgetc(fd);
                out!(lines, "getc {got} eof {}", files.feof(fd));
                files.fclose(fd);
            },
            icarus: &[],
            // Verilator numbers descriptors otherwise, and `$ferror` reports the
            // last error of the process, here that of the missing file.
            verilator: Verilator::Differs(&[(0, "fd 8000002c"), (5, "ferror 2 [No ]")]),
        },
        Case {
            name: "a line that ends the file",
            input: "ab\n",
            verilog: concat!("fd = $fopen(\"@\", \"r\");\n", gets!(), gets!(), "$fclose(fd);"),
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                gets(files, fd, 40, lines);
                gets(files, fd, 40, lines);
                files.fclose(fd);
            },
            icarus: &[],
            verilator: Verilator::Differs(&[]),
        },
        Case {
            name: "ungetc",
            input: "ab\ncdefgh",
            verilog: concat!(
                "fd = $fopen(\"@\", \"r\"); a = $fgetc(fd); b = $fgetc(fd);
                $display(\"R read %0d %0d\", a, b);
                r = $ungetc(8'd81, fd); a = $ftell(fd); $display(\"R unget %0d tell %0d\", r, a);
                r = $ungetc(8'd82, fd); a = $ftell(fd); $display(\"R unget %0d tell %0d\", r, a);\n",
                gets!(),
                "r = $ungetc(-1, fd); a = $fgetc(fd); $display(\"R unget %0d getc %0d\", r, a);
                r = $ungetc(321, fd); a = $fgetc(fd); $display(\"R unget %0d getc %0d\", r, a);
                r = $ungetc(8'd90, fd); r = $fseek(fd, 0, 1); a = $ftell(fd); b = $fgetc(fd);
                $display(\"R seek %0d tell %0d getc %0d\", r, a, b);
                r = $fseek(fd, 0, 2); a = $fgetc(fd); b = $feof(fd); $display(\"R end %0d eof %0d\", a, b);
                r = $ungetc(8'd81, fd); a = $feof(fd); b = $ftell(fd);
                $display(\"R unget %0d eof %0d tell %0d\", r, a, b);
                a = $fgetc(fd); b = $fgetc(fd); $display(\"R getc %0d %0d\", a, b);
                $fclose(fd);"
            ),
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                // Read first: a push back past the start of a file has no
                // position in C.
                let first = files.fgetc(fd);
                out!(lines, "read {first} {}", files.fgetc(fd));
                for byte in *b"QR" {
                    let r = files.ungetc(byte.into(), fd);
                    out!(lines, "unget {r} tell {}", files.ftell(fd));
                }
                gets(files, fd, 40, lines);
                for character in [-1, 321] {
                    let r = files.ungetc(character, fd);
                    out!(lines, "unget {r} getc {}", files.fgetc(fd));
                }
                files.ungetc(90, fd);
                let r = files.fseek(fd, 0, 1);
                let tell = files.ftell(fd);
                out!(lines, "seek {r} tell {tell} getc {}", files.fgetc(fd));
                files.fseek(fd, 0, 2);
                let got = files.fgetc(fd);
                out!(lines, "end {got} eof {}", files.feof(fd));
                let r = files.ungetc(81, fd);
                let feof = files.feof(fd);
                out!(lines, "unget {r} eof {feof} tell {}", files.ftell(fd));
                let first = files.fgetc(fd);
                out!(lines, "getc {first} {}", files.fgetc(fd));
                files.fclose(fd);
            },
            icarus: &[],
            // Verilator keeps a byte pushed back before `$fseek` moves from the
            // position, and reads on past the end it was sent to.
            verilator: Verilator::Differs(&[
                (6, "seek 0 tell 4 getc 100"),
                (7, "end 101 eof 0"),
                (8, "unget 0 eof 0 tell 5"),
                (9, "getc 81 102"),
            ]),
        },
        Case {
            name: "seeks",
            input: "ab\ncdefgh",
            verilog: "fd = $fopen(\"@\", \"r\");
                r = $fseek(fd, -2, 2); a = $ftell(fd); b = $fgetc(fd);
                $display(\"R %0d tell %0d getc %0d\", r, a, b);
                r = $fseek(fd, 100, 0); a = $ftell(fd); b = $fgetc(fd); c = $feof(fd);
                $display(\"R %0d tell %0d getc %0d eof %0d\", r, a, b, c);
                r = $fseek(fd, 3, 0); a = $feof(fd); b = $fgetc(fd);
                $display(\"R %0d eof %0d getc %0d\", r, a, b);
                r = $fseek(fd, 2, 1); a = $ftell(fd); $display(\"R %0d tell %0d\", r, a);
                r = $fseek(fd, -100, 0); c = $ferror(fd, msg);
                $display(\"R %0d ferror %0d [%0s]\", r, c, msg);
                a = $ftell(fd); c = $ferror(fd, msg);
                $display(\"R tell %0d ferror %0d [%0s]\", a, c, msg);
                r = $fseek(fd, 0, 3); $display(\"R op %0d\", r);
                r = $rewind(fd); a = $ftell(fd); $display(\"R rewind %0d tell %0d\", r, a);
                $fclose(fd);",
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                let r = files.fseek(fd, -2, 2);
                let tell = files.ftell(fd);
                out!(lines, "{r} tell {tell} getc {}", files.fgetc(fd));
                let r = files.fseek(fd, 100, 0);
                let tell = files.ftell(fd);
                let got = files.fgetc(fd);
                out!(lines, "{r} tell {tell} getc {got} eof {}", files.feof(fd));
                let r = files.fseek(fd, 3, 0);
                let feof = files.feof(fd);
                out!(lines, "{r} eof {feof} getc {}", files.fgetc(fd));
                let r = files.fseek(fd, 2, 1);
                out!(lines, "{r} tell {}", files.ftell(fd));
                let r = files.fseek(fd, -100, 0);
                out!(lines, "{r} ferror {}", ferror(files, fd));
                let tell = files.ftell(fd);
                out!(lines, "tell {tell} ferror {}", ferror(files, fd));
                out!(lines, "op {}", files.fseek(fd, 0, 3));
                let r = files.rewind(fd);
                out!(lines, "rewind {r} tell {}", files.ftell(fd));
                files.fclose(fd);
            },
            icarus: &[],
            verilator: Verilator::Differs(&[
                (0, "0 tell 7 getc -1"),
                (4, "0 ferror 2 [No ]"),
                (5, "tell -100 ferror 2 [No ]"),
            ]),
        },
        Case {
            name: "a variable narrower than the line",
            input: "abcdef",
            verilog: "fd = $fopen(\"@\", \"r\");
                s12 = 12'hfff; r = $fgets(s12, fd); $display(\"R %0d %h\", r, s12);
                s4 = 4'hf; r = $fgets(s4, fd); $display(\"R %0d %h\", r, s4);
                $fclose(fd);",
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                let line = files.fgets(fd, 1);
                out!(lines, "{} {:03x}", line.len(), line[0]);
                out!(lines, "{} f", files.fgets(fd, 0).len());
                files.fclose(fd);
            },
            icarus: &[],
            // IEEE 1364-2005 §17.2.4.2: the partial byte is not used.
            verilator: Verilator::Differs(&[(0, "2 162"), (1, "1 3")]),
        },
        Case {
            name: "a file open for writing alone",
            input: "",
            verilog: "fd = $fopen(\"@\", \"w\"); $fwrite(fd, \"ab\\ncdefgh\");
                a = $ftell(fd); b = $fgetc(fd); r = $ferror(fd, msg);
                $display(\"R tell %0d getc %0d ferror %0d [%0s]\", a, b, r, msg);
                $fclose(fd);",
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"w");
                files.write(fd, b"ab\ncdefgh");
                let tell = files.ftell(fd);
                let got = files.fgetc(fd);
                out!(lines, "tell {tell} getc {got} ferror {}", ferror(files, fd));
                files.fclose(fd);
            },
            icarus: &[],
            verilator: Verilator::Differs(&[(0, "tell 9 getc -1 ferror 9 [Bad]")]),
        },
        Case {
            name: "update and append",
            input: "ab\ncdefgh",
            verilog: concat!(
                "fd = $fopen(\"@\", \"r+\"); r = $fgetc(fd); r = $fseek(fd, 0, 1); $fwrite(fd, \"X\");
                a = $ftell(fd); b = $fgetc(fd); $display(\"R tell %0d getc %0d\", a, b); $fclose(fd);
                fd = $fopen(\"@\", \"a+\"); a = $ftell(fd); b = $fgetc(fd); c = $ftell(fd);
                $display(\"R tell %0d getc %0d tell %0d\", a, b, c);
                $fwrite(fd, \"Y\"); a = $ftell(fd); r = $fseek(fd, 0, 0); b = $fgetc(fd);
                $display(\"R tell %0d getc %0d\", a, b); $fclose(fd);
                fd = $fopen(\"@\", \"a\"); a = $ftell(fd); $display(\"R tell %0d\", a); $fclose(fd);
                fd = $fopen(\"@\", \"rb\");\n",
                gets!(),
                "$fclose(fd);"
            ),
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r+");
                files.fgetc(fd);
                files.fseek(fd, 0, 1);
                files.write(fd, b"X");
                let tell = files.ftell(fd);
                out!(lines, "tell {tell} getc {}", files.fgetc(fd));
                files.fclose(fd);
                let fd = files.fopen(name, b"a+");
                let before = files.ftell(fd);
                let got = files.fgetc(fd);
                out!(lines, "tell {before} getc {got} tell {}", files.ftell(fd));
                files.write(fd, b"Y");
                let tell = files.ftell(fd);
                files.fseek(fd, 0, 0);
                out!(lines, "tell {tell} getc {}", files.fgetc(fd));
                files.fclose(fd);
                let fd = files.fopen(name, b"a");
                out!(lines, "tell {}", files.ftell(fd));
                files.fclose(fd);
                let fd = files.fopen(name, b"rb");
                gets(files, fd, 40, lines);
                files.fclose(fd);
            },
            icarus: &[],
            // Verilator puts the `X` at the start of the file.
            verilator: Verilator::Differs(&[
                (0, "tell 1 getc 98"),
                (1, "tell 0 getc 88 tell 1"),
                (2, "tell 10 getc 88"),
                (4, "gets 3 000058620a eof 0 tell 3"),
            ]),
        },
        Case {
            name: "fread into a variable",
            input: "ab\ncdefgh",
            verilog: "fd = $fopen(\"@\", \"r\");
                v = 'x; r = $fread(v, fd); $display(\"R %0d %h\", r, v);
                w12 = 'x; r = $fread(w12, fd); $display(\"R %0d %h\", r, w12);
                r = $fseek(fd, -2, 2); v = 32'haabbccdd; r = $fread(v, fd); a = $feof(fd);
                $display(\"R %0d %h eof %0d\", r, v, a);
                v = 32'h11223344; r = $fread(v, fd); a = $feof(fd);
                $display(\"R %0d %h eof %0d\", r, v, a);
                r = $fseek(fd, -3, 2); w40 = 40'haabbccddee; r = $fread(w40, fd);
                $display(\"R %0d %h\", r, w40);
                r = $fseek(fd, -1, 2); w12 = 12'habc; r = $fread(w12, fd);
                $display(\"R %0d %h\", r, w12);
                $fclose(fd);",
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                let read = |files: &mut FileTable, width: u32, before: u64| {
                    let mut value = Vec4::from_u64(width, before);
                    let count = files.fread(fd, &mut value);
                    let digits = width.div_ceil(4) as usize;
                    format!("{count} {:0digits$x}", value.to_u64().unwrap())
                };
                out!(lines, "{}", read(files, 32, 0));
                out!(lines, "{}", read(files, 12, 0));
                files.fseek(fd, -2, 2);
                let line = read(files, 32, 0xaabb_ccdd);
                out!(lines, "{line} eof {}", files.feof(fd));
                let line = read(files, 32, 0x1122_3344);
                out!(lines, "{line} eof {}", files.feof(fd));
                files.fseek(fd, -3, 2);
                out!(lines, "{}", read(files, 40, 0xaa_bbcc_ddee));
                files.fseek(fd, -1, 2);
                out!(lines, "{}", read(files, 12, 0xabc));
                files.fclose(fd);
            },
            icarus: &[],
            // Verilator drops the bytes of an element the file does not fill.
            verilator: Verilator::Differs(&[
                (2, "0 aabbccdd eof 1"),
                (4, "0 aabbccddee"),
                (5, "0 abc"),
            ]),
        },
        Case {
            name: "fread into a memory",
            input: "abcdefgh",
            verilog: concat!(
                "fd = $fopen(\"@\", \"r\");\n",
                load!("down", "down, fd"),
                load!("up", "up, fd"),
                load!("down", "down, fd, 3, 2"),
                load!("up", "up, fd, 3, 2"),
                load!("down", "down, fd, 4"),
                load!("down", "down, fd, 5, 20"),
                load!("down", "down, fd, 7"),
                "r = $fseek(fd, -3, 2); for (i = 0; i <= 3; i = i + 1) m16[i] = 16'heeee;
                r = $fread(m16, fd); a = $feof(fd);
                $display(\"R %0d %h %h %h %h eof %0d\", r, m16[0], m16[1], m16[2], m16[3], a);
                $fclose(fd);"
            ),
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                load(files, fd, (6, 1), None, None, lines);
                load(files, fd, (1, 6), None, None, lines);
                load(files, fd, (6, 1), Some(3), Some(2), lines);
                load(files, fd, (1, 6), Some(3), Some(2), lines);
                load(files, fd, (6, 1), Some(4), None, lines);
                load(files, fd, (6, 1), Some(5), Some(20), lines);
                load(files, fd, (6, 1), Some(7), None, lines);
                files.fseek(fd, -3, 2);
                let memory = Memory {
                    range: (0, 3),
                    width: 16,
                    two_state: false,
                };
                let mut words = [0xeeee_u64; 4];
                let out = files.fread_memory(fd, &memory, None, None, |_| {
                    Vec4::from_u64(16, 0xeeee)
                });
                for (address, value) in out.writes {
                    words[usize::try_from(address).unwrap()] = value.to_u64().unwrap();
                }
                let words: String = words.iter().map(|word| format!(" {word:04x}")).collect();
                out!(lines, "{}{words} eof {}", out.count, files.feof(fd));
                files.fclose(fd);
            },
            icarus: &[],
            verilator: Verilator::Differs(&[
                (6, "1 tell 1: ee ee ee ee ee ee"),
                (7, "0 eeee eeee eeee eeee eof 1"),
            ]),
        },
        Case {
            name: "fscanf, fgets and ungetc on one file",
            input: "12 34\nq\n56",
            verilog: concat!(
                "fd = $fopen(\"@\", \"r\");\n",
                scan_int!(),
                gets!(),
                scan_int!(),
                gets!(),
                "r = $ungetc(8'd57, fd);\n",
                scan_int!(),
                scan_int!(),
                "$fclose(fd);"
            ),
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                scan_int(files, fd, lines);
                gets(files, fd, 40, lines);
                scan_int(files, fd, lines);
                gets(files, fd, 40, lines);
                files.ungetc(57, fd);
                scan_int(files, fd, lines);
                scan_int(files, fd, lines);
                files.fclose(fd);
            },
            icarus: &[],
            verilator: Verilator::Differs(&[]),
        },
        Case {
            name: "multichannel descriptors",
            input: "",
            verilog: "m1 = $fopen(\"m1\"); m2 = $fopen(\"m2\"); $display(\"R %h %h\", m1, m2);
                $fdisplay(m1 | m2, \"both\"); $fclose(m1);
                m1 = $fopen(\"m3\"); $display(\"R %h\", m1);
                a = $fgetc(m2); b = $ftell(m2); $display(\"R getc %0d tell %0d\", a, b);
                $fflush(m2); $fflush;
                fd = $fopen(\"m2\", \"r\"); r = $fgets(s, fd); $display(\"R %0d %h\", r, s);
                $fclose(fd); $fclose(m1); $fclose(m2);",
            ours: |files, _, lines| {
                let (m1, m2) = (files.fopen_channel(b"m1"), files.fopen_channel(b"m2"));
                out!(lines, "{m1:08x} {m2:08x}");
                files.write(m1 | m2, b"both\n");
                files.fclose(m1);
                let m1 = files.fopen_channel(b"m3");
                out!(lines, "{m1:08x}");
                let got = files.fgetc(m2);
                out!(lines, "getc {got} tell {}", files.ftell(m2));
                files.flush(m2);
                files.flush_all();
                let fd = files.fopen(b"m2", b"r");
                let line = files.fgets(fd, 5);
                out!(lines, "{} 626f74680a", line.len());
                for descriptor in [fd, m1, m2] {
                    files.fclose(descriptor);
                }
            },
            icarus: &[],
            // Verilator gives the channels out from bit 30 down.
            verilator: Verilator::Differs(&[
                (0, "40000000 20000000"),
                (1, "40000000"),
                (2, "getc -1 tell 5"),
            ]),
        },
        Case {
            name: "the standard output stays open",
            input: "",
            verilog: "$fclose(32'h8000_0001); $fdisplay(32'h8000_0001, \"R still\");",
            ours: |files, _, lines| {
                files.fclose(STDOUT);
                // The lane's log takes the bytes; the line it prints is this.
                if files.write(STDOUT, b"") {
                    out!(lines, "still");
                }
            },
            icarus: &[],
            verilator: Verilator::Differs(&[]),
        },
        Case {
            name: "a closed descriptor",
            input: "ab",
            verilog: "fd = $fopen(\"@\", \"r\"); $fclose(fd);
                a = $fgetc(fd); b = $ftell(fd); c = $feof(fd); r = $ferror(fd, msg);
                $display(\"R getc %0d tell %0d eof %0d ferror %0d [%0s]\", a, b, c, r, msg);
                fd = $fopen(\"@\", \"r\"); $display(\"R again %h\", fd); $fclose(fd);",
            ours: |files, name, lines| {
                let fd = files.fopen(name, b"r");
                files.fclose(fd);
                let got = files.fgetc(fd);
                let tell = files.ftell(fd);
                let feof = files.feof(fd);
                let error = ferror(files, fd);
                out!(lines, "getc {got} tell {tell} eof {feof} ferror {error}");
                let fd = files.fopen(name, b"r");
                out!(lines, "again {fd:08x}");
                files.fclose(fd);
            },
            icarus: &[],
            verilator: Verilator::LeftOut("Verilator 5.054 and 5.050 can crash on it"),
        },
    ]
}
