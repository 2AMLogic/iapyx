//! The case table: each call as Verilog writes it and as the scanner takes
//! it. The unit test reads nothing from it; `scan_differential.rs` runs it
//! through both pinned references.

use iapyx_value::{Sign, Vec4};

/// A destination of a case: its type and the value it holds before the call.
pub struct Dest {
    pub kind: Kind,
    pub init: Init,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Int {
        width: u32,
        sign: Sign,
        two_state: bool,
    },
    Real,
}

pub enum Init {
    Bits(Vec4),
    Real(f64),
}

/// One call of a case: its format and the destinations it assigns, by index.
pub struct Read {
    pub format: &'static str,
    pub dests: Vec<usize>,
}

/// What a reference prints for a destination, where it parts from iapyx.
pub enum Expected {
    Bits(&'static str),
    Real(f64),
    /// What iapyx reads.
    Same,
    /// The value the destination held before the call.
    Kept,
}

/// A reference that reads something else than this crate.
pub struct Difference {
    pub simulator: &'static str,
    pub reason: &'static str,
    /// What the call returns there, when that differs too.
    pub returns: Option<i64>,
    /// The value of each destination of the case after the call.
    pub values: Vec<Expected>,
}

pub struct Case {
    pub name: &'static str,
    /// The input, as the body of a Verilog string literal.
    pub input: &'static str,
    pub reads: Vec<Read>,
    pub destinations: Vec<Dest>,
    /// The reads are `$fscanf` calls on a file holding the input, and the
    /// position after each is compared.
    pub file: bool,
    /// The `$timeformat` state in force: units, precision, suffix, width.
    pub time_format: Option<(i8, u32, &'static str, u32)>,
    /// Icarus Verilog refuses `$sscanf` with fewer than three arguments, so
    /// a format without a conversion is given an unused destination there.
    pub dummy: bool,
    /// A reference that does not run the case, and why.
    pub skips: Vec<(&'static str, &'static str)>,
    /// A reference that reads something else, and what it reads.
    pub differs: Option<Difference>,
}

/// A 32-bit signed integer.
pub const INT: Kind = Kind::Int {
    width: 32,
    sign: Sign::Signed,
    two_state: false,
};

fn uint(width: u32) -> Kind {
    Kind::Int {
        width,
        sign: Sign::Unsigned,
        two_state: false,
    }
}

fn sint(width: u32) -> Kind {
    Kind::Int {
        width,
        sign: Sign::Signed,
        two_state: false,
    }
}

/// A two-state `bit` vector.
fn two(width: u32) -> Kind {
    Kind::Int {
        width,
        sign: Sign::Unsigned,
        two_state: true,
    }
}

fn bits(width: u32, value: u128) -> Init {
    Init::Bits(Vec4::from_u128(width, value))
}

fn hex(init: u128) -> Init {
    bits(32, init)
}

const REAL: Kind = Kind::Real;
const ONE: Init = Init::Real(1.5);

/// A case of one `$sscanf` read with one destination.
macro_rules! one {
    ($name:literal, $input:literal, $format:literal, $kind:expr, $init:expr $(, $skip:expr)*) => {
        Case {
            name: $name,
            input: $input,
            reads: vec![read($format, vec![0])],
            destinations: vec![Dest { kind: $kind, init: $init }],
            file: false,
            time_format: None,
            dummy: false,
            skips: vec![$($skip),*],
            differs: None,
        }
    };
}

fn read(format: &'static str, dests: Vec<usize>) -> Read {
    Read { format, dests }
}

const fn dest(kind: Kind, init: Init) -> Dest {
    Dest { kind, init }
}

fn int_init(init: u128) -> Init {
    bits(32, init)
}

const IV: (&str, &str) = (
    "iverilog",
    "Icarus Verilog 13.0 stops on this format, or cannot build the case",
);
const VL: (&str, &str) = (
    "verilator",
    "Verilator 5.054 refuses to build this format, or stops on it",
);

/// Every case.
pub fn cases() -> Vec<Case> {
    vec![
        // The return value and what stays unassigned.
        one!("abc into %d", "abc", "%d", INT, int_init(0xdeadbeef)),
        one!("empty into %d", "", "%d", INT, int_init(0xdeadbeef)),
        Case {
            name: "two %d over 12",
            input: "12",
            reads: vec![read("%d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: false,
            time_format: None,
            dummy: false,
            skips: vec![VL],
            differs: None,
        },
        Case {
            name: "width and suppression",
            input: "abc=1234-5%",
            reads: vec![read("abc=%2d%*2d%d%%", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: None,
        },
        one!(
            "a % after a number",
            "5%",
            "%d%%",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "no % after a number",
            "5",
            "%d%%",
            INT,
            int_init(0xdeadbeef)
        ),
        Case {
            name: "whitespace around a number",
            input: "  12  ",
            reads: vec![read("%d", vec![0]), read(" %d ", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            ..blank("whitespace around a number", "  12  ")
        },
        one!(
            "a tab in the format",
            "a\t12b",
            "a %db",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "a newline in the input",
            "a\n12b",
            "a %db",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "a newline in the format",
            "a12b",
            "a\n%db",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "two blanks in the input",
            "a  b5",
            "a b%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "two blanks in the format",
            "ab5",
            "a  b%d",
            INT,
            int_init(0xdeadbeef)
        ),
        Case {
            name: "a blank before a literal",
            input: " a5",
            reads: vec![read("a%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 skips white space before a literal of the format",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000101")],
            }),
        },
        Case {
            name: "a blank within a literal",
            input: "a b5",
            reads: vec![read("ab%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 skips white space before a literal of the format",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000101")],
            }),
        },
        one!(
            "a literal after a number",
            "17,25",
            "%d; %d",
            INT,
            int_init(0xdeadbeef),
            VL
        ),
        Case {
            name: "a comma that is a semicolon",
            input: "17;25",
            reads: vec![read("%d, %d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: None,
        },
        Case {
            name: "an x between two numbers",
            input: "12x3",
            reads: vec![read("%d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 stops a decimal field at an x after a digit",
                returns: Some(1),
                values: vec![Expected::Same, Expected::Kept],
            }),
        },
        // The end of the input before any assignment.
        Case {
            name: "the input ends after the literals",
            input: "ab",
            reads: vec![read("ab%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 returns -1 only when the input is empty at the start",
                returns: Some(0),
                values: vec![Expected::Same],
            }),
        },
        Case {
            name: "the input ends within a literal",
            input: "ab",
            reads: vec![read("abc%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 returns -1 only when the input is empty at the start",
                returns: Some(0),
                values: vec![Expected::Same],
            }),
        },
        Case {
            name: "white space then the end",
            input: "  ",
            reads: vec![read(" %d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 returns -1 only when the input is empty at the start",
                returns: Some(0),
                values: vec![Expected::Same],
            }),
        },
        Case {
            name: "one blank then %d",
            input: " ",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 returns -1 only when the input is empty at the start",
                returns: Some(0),
                values: vec![Expected::Same],
            }),
        },
        Case {
            name: "empty input and empty format",
            input: "",
            reads: vec![read("", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: true,
            skips: vec![VL],
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 returns -1 only when the input is empty at the start",
                returns: Some(-1),
                values: vec![Expected::Same],
            }),
        },
        Case {
            name: "a character and an empty format",
            input: "x",
            reads: vec![read("", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: true,
            skips: vec![VL],
            differs: None,
        },
        // A file: the cursor after each read.
        Case {
            name: "a file: two reads and their positions",
            input: "17,25",
            reads: vec![read("%d", vec![0]), read(",%d", vec![1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: true,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: None,
        },
        Case {
            name: "a file: a literal that does not match stays",
            input: "17;25",
            reads: vec![read("%d,%d", vec![0, 1]), read(";%d", vec![1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: true,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: None,
        },
        Case {
            name: "a file: white space skipped, then the end",
            input: "12  ",
            reads: vec![read("%d %d", vec![0, 1]), read("%d", vec![1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: true,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: None,
        },
        // Characters.
        one!("a blank then %c", " x", "%c", uint(32), hex(0xdeadbeef)),
        one!("a tab then %c", "\\tx", "%c", uint(32), hex(0xdeadbeef)),
        one!(
            "%c after a blank in the format",
            " x",
            " %c",
            uint(32),
            hex(0xdeadbeef)
        ),
        Case {
            name: "two %c over a blank and a letter",
            input: " x y",
            reads: vec![read("%c%c", vec![0, 1]), read("%c %c", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("two %c over a blank and a letter", " x y")
        },
        Case {
            name: "two %c over a letter and two blanks",
            input: "x  y",
            reads: vec![read("%c%c", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("two %c over a letter and two blanks", "x  y")
        },
        Case {
            name: "a width on %c",
            input: "abc",
            reads: vec![read("%2c%2c", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("a width on %c", "abc")
        },
        Case {
            name: "the end before %c",
            input: "",
            reads: vec![read("%c", vec![0])],
            destinations: vec![dest(uint(32), hex(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads the terminating NUL of a string under %c",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000000")],
            }),
        },
        one!("%c into a signed byte", "A", "%c", sint(8), bits(8, 0x5a)),
        one!("%c into 7 bits", "a", "%c", uint(7), bits(7, 0x55)),
        one!("%c into 12 bits", "a", "%c", uint(12), bits(12, 0x555)),
        Case {
            name: "a number and a character",
            input: "5 x",
            reads: vec![read("%d %c", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(uint(32), hex(0xcafebabe))],
            ..blank("a number and a character", "5 x")
        },
        Case {
            name: "a number then the end before %c",
            input: "5",
            reads: vec![read("%d %c", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(uint(32), hex(0xcafebabe))],
            ..blank("a number then the end before %c", "5")
        },
        // Strings.
        one!(
            "a blank then %s",
            " x",
            "%s",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        Case {
            name: "two %s",
            input: "x y",
            reads: vec![read("%s%s", vec![0, 1])],
            destinations: vec![
                dest(uint(64), bits(64, 0x5555555555555555)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("two %s", "x y")
        },
        one!(
            "%s skips the blanks around",
            "  hello  world ",
            "%s",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        one!(
            "%2s",
            "hello",
            "%2s",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        one!(
            "%9s",
            "hello",
            "%9s",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        Case {
            name: "%s twice over one word",
            input: "hello",
            reads: vec![read("%s%s", vec![0, 1])],
            destinations: vec![
                dest(uint(64), bits(64, 0x5555555555555555)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("%s twice over one word", "hello")
        },
        one!(
            "%s into 96 bits",
            "hello",
            "%s",
            uint(96),
            bits(96, 0x555555555555555555555555)
        ),
        one!(
            "%s into 32 bits keeps the last four",
            "hello",
            "%s",
            uint(32),
            hex(0xdeadbeef)
        ),
        one!(
            "%s into 8 bits keeps the last",
            "hello",
            "%s",
            uint(8),
            bits(8, 0x5a)
        ),
        one!("%s into 7 bits", "a", "%s", uint(7), bits(7, 0x55)),
        one!("%s into 12 bits", "ab", "%s", uint(12), bits(12, 0x555)),
        Case {
            name: "%*s then a number",
            input: "12 34",
            reads: vec![read("%*s%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            ..blank("%*s then a number", "12 34")
        },
        Case {
            name: "%*c then a number",
            input: "  12",
            reads: vec![read("%*c%d", vec![0]), read("%*2c%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            ..blank("%*c then a number", "  12")
        },
        // Decimal numbers.
        one!("x under %d", "x", "%d", INT, int_init(0xdeadbeef)),
        one!("z under %d", "z", "%d", INT, int_init(0xdeadbeef)),
        Case {
            name: "? under %d",
            input: "?",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 reads `?` as x",
                returns: None,
                values: vec![Expected::Bits("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")],
            }),
        },
        Case {
            name: "an x then a digit, twice",
            input: "x1 2",
            reads: vec![read("%d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads the digits after a leading x of a decimal field",
                returns: None,
                values: vec![
                    Expected::Bits("00000000000000000000000000000000"),
                    Expected::Bits("00000000000000000000000000000010"),
                ],
            }),
        },
        Case {
            name: "a digit then an x, twice",
            input: "1x 2",
            reads: vec![read("%d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads the x after a digit of a decimal field",
                returns: None,
                values: vec![
                    Expected::Same,
                    Expected::Bits("00000000000000000000000000000010"),
                ],
            }),
        },
        Case {
            name: "an x and a z, twice",
            input: "xz",
            reads: vec![read("%d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a leading x and the z after it as one decimal field",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000000"), Expected::Kept],
            }),
        },
        one!(
            "an underscore between digits",
            "1_000",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "two underscores between digits",
            "1__0",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "an underscore after the digits",
            "1_",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        Case {
            name: "an underscore before the digits",
            input: "_1",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads an underscore before the first digit",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000001")],
            }),
        },
        one!("-5", "-5", "%d", INT, int_init(0xdeadbeef)),
        one!("+5", "+5", "%d", INT, int_init(0xdeadbeef)),
        Case {
            name: "a minus alone",
            input: "-",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a sign alone as 0",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000000")],
            }),
        },
        Case {
            name: "a plus alone",
            input: "+",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a sign alone as 0",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000000")],
            }),
        },
        one!(
            "a blank before a minus",
            " -5",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        Case {
            name: "a minus, a blank, the digits",
            input: "- 5",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a sign alone as 0",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000000")],
            }),
        },
        one!(
            "a minus and a plus before 5",
            "--5",
            "%d",
            INT,
            int_init(0xdeadbeef),
            VL
        ),
        one!("4294967295", "4294967295", "%d", INT, int_init(0xdeadbeef)),
        one!("4294967296", "4294967296", "%d", INT, int_init(0xdeadbeef)),
        one!("leading zeros", "0012", "%d", INT, int_init(0xdeadbeef)),
        one!(
            "an exponent under %d",
            "1e3",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "a fraction under %d",
            "1.5",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "2^64 into 64 bits",
            "18446744073709551616",
            "%d",
            uint(64),
            bits(64, 0x5555555555555555),
            VL
        ),
        one!(
            "2^64-1 into 64 bits",
            "18446744073709551615",
            "%d",
            uint(64),
            bits(64, 0x5555555555555555),
            VL
        ),
        one!(
            "2^64 into 128 bits",
            "18446744073709551616",
            "%d",
            uint(128),
            bits(128, 0x55555555555555555555555555555555),
            VL
        ),
        one!(
            "2^64-1 into 128 bits",
            "18446744073709551615",
            "%d",
            uint(128),
            bits(128, 0x55555555555555555555555555555555),
            VL
        ),
        one!(
            "2^64 into 41 bits",
            "18446744073709551616",
            "%d",
            uint(41),
            bits(41, 0x1555555555),
            VL
        ),
        Case {
            name: "a width of 0",
            input: "5",
            reads: vec![read("%0d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a width of 0 as no limit",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000101")],
            }),
        },
        // Widths.
        Case {
            name: "%3d then %d",
            input: "123456",
            reads: vec![read("%3d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            ..blank("%3d then %d", "123456")
        },
        Case {
            name: "%1d then %2d",
            input: "123456",
            reads: vec![read("%1d%2d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            ..blank("%1d then %2d", "123456")
        },
        Case {
            name: "a sign within a width of 2",
            input: "-123",
            reads: vec![read("%2d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            ..blank("a sign within a width of 2", "-123")
        },
        Case {
            name: "a sign within a width of 3",
            input: "-123",
            reads: vec![read("%3d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            ..blank("a sign within a width of 3", "-123")
        },
        one!(
            "a width past the digits",
            "123",
            "%10d",
            INT,
            int_init(0xdeadbeef)
        ),
        Case {
            name: "%*d then %d",
            input: "12 34 56",
            reads: vec![read("%*d%d", vec![0]), read("%d%*d%d", vec![0, 1])],
            destinations: vec![dest(INT, int_init(111)), dest(INT, int_init(222))],
            ..blank("%*d then %d", "12 34 56")
        },
        Case {
            name: "%*d over the input",
            input: "12",
            reads: vec![read("%*d%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 returns -1 only when the input is empty at the start",
                returns: Some(0),
                values: vec![Expected::Same],
            }),
        },
        one!("the end before %*d", "", "%*d%d", INT, int_init(0xdeadbeef)),
        Case {
            name: "an x before %*d",
            input: "x",
            reads: vec![read("%*d%d", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 returns -1 only when the input is empty at the start",
                returns: Some(0),
                values: vec![Expected::Same],
            }),
        },
        // Hexadecimal.
        one!("ff under %h", "ff", "%h", uint(32), hex(0xdeadbeef)),
        one!("FF under %h", "FF", "%h", uint(32), hex(0xdeadbeef)),
        one!("x under %h", "x", "%h", uint(32), hex(0xdeadbeef)),
        one!("1x under %h", "1x", "%h", uint(32), hex(0xdeadbeef)),
        one!("x1 under %h", "x1", "%h", uint(32), hex(0xdeadbeef)),
        Case {
            name: "? under %h",
            input: "?",
            reads: vec![read("%h", vec![0])],
            destinations: vec![dest(uint(32), hex(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 reads `?` as x",
                returns: None,
                values: vec![Expected::Bits("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")],
            }),
        },
        one!("1_0 under %h", "1_0", "%h", uint(32), hex(0xdeadbeef)),
        one!("x_1 under %h", "x_1", "%h", uint(32), hex(0xdeadbeef)),
        one!("1_ under %h", "1_", "%h", uint(32), hex(0xdeadbeef)),
        Case {
            name: "_1 under %h",
            input: "_1",
            reads: vec![read("%h", vec![0])],
            destinations: vec![dest(uint(32), hex(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads an underscore before the first digit",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000001")],
            }),
        },
        one!("-ff under %h", "-ff", "%h", uint(32), hex(0xdeadbeef)),
        one!("+ff under %h", "+ff", "%h", uint(32), hex(0xdeadbeef)),
        one!(
            "nine digits into 32 bits",
            "fffffffff",
            "%h",
            uint(32),
            hex(0xdeadbeef)
        ),
        Case {
            name: "1xz under %h",
            input: "1xz",
            reads: vec![read("%h", vec![0])],
            destinations: vec![dest(uint(32), hex(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 stops a based field at a z after an x",
                returns: None,
                values: vec![Expected::Bits("00000000000000000000000100000000")],
            }),
        },
        one!("zx under %h", "zx", "%h", uint(32), hex(0xdeadbeef)),
        Case {
            name: "ff under %x",
            input: "ff",
            reads: vec![read("%x", vec![0])],
            destinations: vec![dest(uint(32), hex(0xdeadbeef))],
            ..blank("ff under %x", "ff")
        },
        Case {
            name: "ff01 as two %2h",
            input: "ff01",
            reads: vec![read("%2h%2h", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("ff01 as two %2h", "ff01")
        },
        Case {
            name: "1x1 as %2h and %h",
            input: "1x1",
            reads: vec![read("%2h%h", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("1x1 as %2h and %h", "1x1")
        },
        Case {
            name: "1_1 as %2h and %h",
            input: "1_1",
            reads: vec![read("%2h%h", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("1_1 as %2h and %h", "1_1")
        },
        Case {
            name: "1_1 as %3h and %h",
            input: "1_1",
            reads: vec![read("%3h%h", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("1_1 as %3h and %h", "1_1")
        },
        one!("ff into a signed byte", "ff", "%h", sint(8), bits(8, 0x5a)),
        one!("ff into 12 bits", "ff", "%h", uint(12), bits(12, 0x555)),
        one!(
            "ff into 41 bits",
            "ff",
            "%h",
            uint(41),
            bits(41, 0x1555555555)
        ),
        one!("f into 8 bits", "f", "%h", uint(8), bits(8, 0x5a)),
        one!(
            "16 f's into 64 bits",
            "ffffffffffffffff",
            "%h",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        one!(
            "17 f's into 128 bits",
            "fffffffffffffffff",
            "%h",
            uint(128),
            bits(128, 0x55555555555555555555555555555555)
        ),
        one!(
            "1_0000_0000_0000_0000 into 128 bits",
            "1_0000_0000_0000_0000",
            "%h",
            uint(128),
            bits(128, 0x55555555555555555555555555555555)
        ),
        // Octal.
        one!("777 under %o", "777", "%o", uint(32), hex(0xdeadbeef)),
        one!("8 under %o", "8", "%o", uint(32), hex(0xdeadbeef)),
        one!("x under %o", "x", "%o", uint(32), hex(0xdeadbeef)),
        one!("-7 under %o", "-7", "%o", uint(32), hex(0xdeadbeef)),
        one!(
            "22 7's into 128 bits",
            "7777777777777777777777",
            "%o",
            uint(128),
            bits(128, 0x55555555555555555555555555555555)
        ),
        // Binary.
        one!("1010 under %b", "1010", "%b", uint(32), hex(0xdeadbeef)),
        Case {
            name: "x1?0z under %b",
            input: "x1?0z",
            reads: vec![read("%b", vec![0])],
            destinations: vec![dest(uint(32), hex(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 reads `?` as x",
                returns: None,
                values: vec![Expected::Bits("xxxxxxxxxxxxxxxxxxxxxxxxxxxx1x0z")],
            }),
        },
        one!("-1 under %b", "-1", "%b", uint(32), hex(0xdeadbeef)),
        one!("2 under %b", "2", "%b", uint(32), hex(0xdeadbeef)),
        Case {
            name: "1010 as two %2b",
            input: "1010",
            reads: vec![read("%2b%2b", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("1010 as two %2b", "1010")
        },
        Case {
            name: "36 ones as %b into 33 bits",
            input: "1_1111_1111_1111_1111_1111_1111_1111_1111",
            reads: vec![read("%b", vec![0])],
            destinations: vec![dest(uint(33), bits(33, 0x155555555))],
            file: false,
            time_format: None,
            dummy: false,
            skips: vec![IV],
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 stops a binary field at the second underscore",
                returns: None,
                values: vec![Expected::Bits("000000111111111111111111111111111")],
            }),
        },
        // Signed destinations.
        one!("-5 into a signed byte", "-5", "%d", sint(8), bits(8, 0x5a)),
        one!(
            "128 into a signed byte",
            "128",
            "%d",
            sint(8),
            bits(8, 0x5a)
        ),
        one!("-129 into 8 bits", "-129", "%d", uint(8), bits(8, 0x5a)),
        one!(
            "129 into a signed byte",
            "129",
            "%d",
            sint(8),
            bits(8, 0x5a)
        ),
        one!(
            "255 into a signed byte",
            "255",
            "%d",
            sint(8),
            bits(8, 0x5a)
        ),
        one!(
            "2147483648 into an integer",
            "2147483648",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "4294967295 into an integer",
            "4294967295",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "-2147483649 into an integer",
            "-2147483649",
            "%d",
            INT,
            int_init(0xdeadbeef)
        ),
        one!(
            "-1 under %h into a signed int",
            "-1",
            "%h",
            sint(32),
            int_init(0x55555555)
        ),
        one!(
            "ff under %h into a signed int",
            "ff",
            "%h",
            sint(32),
            int_init(0x55555555)
        ),
        // Two-state destinations.
        Case {
            name: "x under %d into a bit vector",
            input: "x",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(two(32), bits(32, 0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 writes x and z into a two-state destination",
                returns: None,
                values: vec![Expected::Bits("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")],
            }),
        },
        Case {
            name: "1x under %h into a bit vector",
            input: "1x",
            reads: vec![read("%h", vec![0])],
            destinations: vec![dest(two(8), bits(8, 0x5a))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 writes x and z into a two-state destination",
                returns: None,
                values: vec![Expected::Bits("0001xxxx")],
            }),
        },
        // Reals.
        one!("1.5 under %f", "1.5", "%f", REAL, ONE),
        one!("-1.5 under %f", "-1.5", "%f", REAL, ONE),
        one!("1e3 under %f", "1e3", "%f", REAL, ONE),
        one!("1.5e-2 under %e", "1.5e-2", "%e", REAL, ONE),
        one!("2 under %g", "2", "%g", REAL, ONE),
        one!("+2.5 under %g", "+2.5", "%g", REAL, ONE),
        one!(".5 under %g", ".5", "%g", REAL, ONE),
        one!("5. under %g", "5.", "%g", REAL, ONE),
        Case {
            name: "e5 under %g",
            input: "e5",
            reads: vec![read("%g", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a real field without digits as 0",
                returns: Some(1),
                values: vec![Expected::Real(0.0)],
            }),
        },
        Case {
            name: "a minus under %g",
            input: "-",
            reads: vec![read("%g", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a real field without digits as 0",
                returns: Some(1),
                values: vec![Expected::Real(0.0)],
            }),
        },
        one!("letters under %f", "abc", "%f", REAL, ONE),
        one!("1.5x under %f", "1.5x", "%f", REAL, ONE),
        Case {
            name: "a real then a number",
            input: "1.5 2",
            reads: vec![read("%f%d", vec![0, 1])],
            destinations: vec![dest(REAL, ONE), dest(INT, int_init(0xdeadbeef))],
            ..blank("a real then a number", "1.5 2")
        },
        one!("1.5 under %2f", "1.5", "%2f", REAL, ONE),
        one!("12.5 under %3f", "12.5", "%3f", REAL, ONE),
        one!("inf under %f", "inf", "%f", REAL, ONE),
        one!("nan under %f", "nan", "%f", REAL, ONE),
        Case {
            name: "1.5 under %f into an integer",
            input: "1.5",
            reads: vec![read("%f", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 writes 0 for a real into an integral destination",
                returns: None,
                values: vec![Expected::Bits("00000000000000000000000000000000")],
            }),
        },
        Case {
            name: "2.5 under %f into a signed byte",
            input: "2.5",
            reads: vec![read("%f", vec![0])],
            destinations: vec![dest(sint(8), bits(8, 0x5a))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 writes 0 for a real into an integral destination",
                returns: None,
                values: vec![Expected::Bits("00000000")],
            }),
        },
        Case {
            name: "5 under %d into a real",
            input: "5",
            reads: vec![read("%d", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 writes 0.0 for a number into a real destination",
                returns: None,
                values: vec![Expected::Real(0.0)],
            }),
        },
        Case {
            name: "ff under %h into a real",
            input: "ff",
            reads: vec![read("%h", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 writes 0.0 for a number into a real destination",
                returns: None,
                values: vec![Expected::Real(0.0)],
            }),
        },
        Case {
            name: "an exponent without digits",
            input: "1e",
            reads: vec![read("%g", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 reads no field that ends in an exponent without digits",
                returns: Some(0),
                values: vec![Expected::Kept],
            }),
        },
        Case {
            name: "a width that cuts an exponent",
            input: "1.5e3",
            reads: vec![read("%4f", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 reads no field that ends in an exponent without digits",
                returns: Some(0),
                values: vec![Expected::Kept],
            }),
        },
        // Times.
        one!("1500 under %t into a real", "1500", "%t", REAL, ONE),
        one!("10000 under %t", "10000", "%t", INT, int_init(0xdeadbeef)),
        one!("10ns under %t", "10ns", "%t", INT, int_init(0xdeadbeef)),
        one!("-3 under %t", "-3", "%t", INT, int_init(0xdeadbeef)),
        one!("1e3 under %t into a real", "1e3", "%t", REAL, ONE),
        Case {
            name: "1500 under %t",
            input: "1500",
            reads: vec![read("%t", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 cuts a time it writes to an integral destination",
                returns: None,
                values: vec![Expected::Bits("00000000000000000000000000000001")],
            }),
        },
        Case {
            name: "2.5 under %t into a real",
            input: "2.5",
            reads: vec![read("%t", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "iverilog",
                reason: "Icarus Verilog 13.0 rounds a time to a whole unit of the precision first",
                returns: None,
                values: vec![Expected::Real(0.003)],
            }),
        },
        Case {
            name: "1500 under %t with $timeformat in microseconds",
            input: "1500",
            reads: vec![read("%t", vec![0])],
            destinations: vec![dest(REAL, ONE)],
            file: false,
            time_format: Some((-6, 0, " us", 0)),
            dummy: false,
            skips: Vec::new(),
            differs: None,
        },
        // Unformatted data.
        one!(
            "abcdefgh under %u",
            "abcdefgh",
            "%u",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        Case {
            name: "abcdefghijklmnop under %z",
            input: "abcdefghijklmnop",
            reads: vec![read("%z", vec![0])],
            destinations: vec![dest(uint(64), bits(64, 0x5555555555555555))],
            file: false,
            time_format: None,
            dummy: false,
            // Icarus Verilog 13.0 reads the words of a multi-word `%z` in
            // another order than it writes them, so the case runs in
            // Verilator alone.
            skips: vec![IV],
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 holds two states, so the word that marks the unknown bits of %z is read and dropped",
                returns: None,
                values: vec![Expected::Bits(
                    "0110110001101011011010100110100101100100011000110110001001100001",
                )],
            }),
        },
        one!(
            "abcdefgh under %z into 64 bits",
            "abcdefgh",
            "%z",
            uint(64),
            bits(64, 0x5555555555555555),
            VL
        ),
        one!("abcd under %u", "abcd", "%u", uint(32), hex(0xdeadbeef)),
        one!(
            "abcd under %u into 12 bits",
            "abcd",
            "%u",
            uint(12),
            bits(12, 0x555)
        ),
        one!(
            "abcd under %u into 33 bits",
            "abcd",
            "%u",
            uint(33),
            bits(33, 0x155555555)
        ),
        one!(
            "abcd under %u into 8 bits",
            "abcd",
            "%u",
            uint(8),
            bits(8, 0x5a)
        ),
        Case {
            name: "abcd under %u into 128 bits",
            input: "abcd",
            reads: vec![read("%u", vec![0])],
            destinations: vec![dest(uint(128), bits(128, 0x55555555555555555555555555555555))],
            file: false,
            time_format: None,
            dummy: false,
            skips: Vec::new(),
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads one word under %u whatever the width of the destination",
                returns: None,
                values: vec![Expected::Bits("00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001100100011000110110001001100001")],
            }),
        },
        one!(
            "abcdefg under %u into 64 bits",
            "abcdefg",
            "%u",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        one!(
            "abcdefghijklmno under %z into 64 bits",
            "abcdefghijklmno",
            "%z",
            uint(64),
            bits(64, 0x5555555555555555)
        ),
        Case {
            name: "abcdefghij as two %u",
            input: "abcdefghij",
            reads: vec![read("%u%u", vec![0, 1])],
            destinations: vec![
                dest(uint(32), hex(0xdeadbeef)),
                dest(uint(32), hex(0xcafebabe)),
            ],
            ..blank("abcdefghij as two %u", "abcdefghij")
        },
        // The capital letters.
        Case {
            name: "%B reads 1 in Verilator",
            input: "1",
            reads: vec![read("%B", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: vec![IV],
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a capital conversion letter",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000000000001")],
            }),
        },
        Case {
            name: "%H reads ff in Verilator",
            input: "ff",
            reads: vec![read("%H", vec![0])],
            destinations: vec![dest(INT, int_init(0xdeadbeef))],
            file: false,
            time_format: None,
            dummy: false,
            skips: vec![IV],
            differs: Some(Difference {
                simulator: "verilator",
                reason: "Verilator 5.054 reads a capital conversion letter",
                returns: Some(1),
                values: vec![Expected::Bits("00000000000000000000000011111111")],
            }),
        },
    ]
}

/// A case whose later reads reuse the destinations of its first.
fn blank(name: &'static str, input: &'static str) -> Case {
    Case {
        name,
        input,
        reads: Vec::new(),
        destinations: vec![],
        file: false,
        time_format: None,
        dummy: false,
        skips: Vec::new(),
        differs: None,
    }
}
