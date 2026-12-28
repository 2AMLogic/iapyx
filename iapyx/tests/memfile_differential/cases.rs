//! The case table: a memory, a file and a call, as Verilog writes them. The
//! unit test reads nothing from it; `memfile_differential.rs` runs it through
//! both references and `iapyx::memfile`.
//!
//! A case whose `differs` is set loads something else in the reference it
//! names. Each record gives the address and both expected values.
//! A case whose `stops` is set ends the run of the reference it names with an
//! error; the differential test runs each of them alone and checks that it
//! does.

use std::path::{Path, PathBuf};

use iapyx::memfile::{read, write, Base, Memory};
use iapyx_value::Vec4;

struct Difference {
    simulator: &'static str,
    reason: &'static str,
    /// (address, iapyx word, reference word), with words in hexadecimal.
    words: &'static [(i64, u128, u128)],
}

pub struct Case {
    pub name: &'static str,
    /// The declared range, as the declaration writes it.
    pub range: (i64, i64),
    pub width: u32,
    pub base: Base,
    pub two_state: bool,
    pub text: String,
    pub start: Option<i64>,
    pub finish: Option<i64>,
    /// The reference that loads something else here, and why.
    differs: Option<Difference>,
    /// The reference that stops its run here, and why.
    pub stops: Option<(&'static str, &'static str)>,
}

fn case(name: &'static str, range: (i64, i64), width: u32, base: Base, text: String) -> Case {
    Case {
        name,
        range,
        width,
        base,
        two_state: false,
        text,
        start: None,
        finish: None,
        differs: None,
        stops: None,
    }
}

/// A file of hexadecimal digits for eight bits at `[0:3]`.
pub(super) fn hex(name: &'static str, text: &str) -> Case {
    case(name, (0, 3), 8, Base::Hex, text.to_owned())
}

/// A file of binary digits for eight bits at `[0:3]`.
fn binary(name: &'static str, text: &str) -> Case {
    case(name, (0, 3), 8, Base::Binary, text.to_owned())
}

impl Case {
    fn with_range(mut self, range: (i64, i64)) -> Case {
        self.range = range;
        self
    }

    fn call(mut self, start: Option<i64>, finish: Option<i64>) -> Case {
        self.start = start;
        self.finish = finish;
        self
    }

    fn two_state(mut self) -> Case {
        self.two_state = true;
        self
    }

    fn differs(
        mut self,
        simulator: &'static str,
        reason: &'static str,
        words: &'static [(i64, u128, u128)],
    ) -> Case {
        self.differs = Some(Difference {
            simulator,
            reason,
            words,
        });
        self
    }

    fn stops(mut self, simulator: &'static str, why: &'static str) -> Case {
        self.stops = Some((simulator, why));
        self
    }

    /// The memory of the case for the reader. Verilator's elements hold two
    /// states whatever their type (IEEE 1800-2017 §21.4.2, applied to all).
    fn memory(&self, simulator: &str) -> Memory {
        Memory {
            range: self.range,
            width: self.width,
            two_state: self.two_state || simulator == "verilator",
        }
    }

    /// The lowest and the highest address.
    pub fn addresses(&self) -> (i64, i64) {
        (
            self.range.0.min(self.range.1),
            self.range.0.max(self.range.1),
        )
    }

    /// The file the case reads, in `dir`.
    pub fn file(&self, dir: &Path, index: usize) -> PathBuf {
        dir.join(format!("case{index}.dat"))
    }

    /// The output filename relative to each simulator's working directory.
    pub fn output(index: usize) -> PathBuf {
        PathBuf::from(format!("out{index}.dat"))
    }

    /// The element type as the declaration writes it.
    pub fn element(&self) -> String {
        let kind = if self.two_state { "bit" } else { "reg" };
        if self.width == 1 {
            kind.to_owned()
        } else {
            format!("{kind} [{}:0]", self.width - 1)
        }
    }

    /// The declaration of the memory, `name` being its own.
    pub fn declaration(&self, name: &str) -> String {
        format!(
            "  {} {} [{}:{}];",
            self.element(),
            name,
            self.range.0,
            self.range.1
        )
    }

    /// The value the testbench puts at `address` before the load: a pattern
    /// that differs from one address to the next, so that a word written to
    /// the wrong address is seen.
    pub fn preload(&self, address: i64) -> Vec4 {
        Vec4::from_u128(self.width, 0xA5A5_5A5A_5A5A_5A5A ^ address as u128)
    }

    /// The value as a literal the testbench assigns.
    fn literal(&self, value: &Vec4) -> String {
        let digits = self.width.div_ceil(4) as usize;
        format!(
            "{}'h{:0digits$x}",
            self.width,
            value.to_u128().expect("a two-state pattern")
        )
    }

    /// The reference's expected memory. Check iapyx's side of each recorded
    /// disagreement before substituting the reference's word at that address.
    pub fn expected_words(&self, simulator: &str) -> Vec<Vec4> {
        let (low, high) = self.addresses();
        let mut words: Vec<Vec4> = (low..=high).map(|a| self.preload(a)).collect();
        let load = read(
            &self.text,
            &self.memory(simulator),
            self.base,
            self.start,
            self.finish,
        );
        for (address, value) in load.writes {
            words[(address - low) as usize] = value;
        }
        if let Some(record) = self.differs.as_ref().filter(|r| r.simulator == simulator) {
            for &(address, ours, theirs) in record.words {
                let word = &mut words[(address - low) as usize];
                assert_eq!(
                    *word,
                    Vec4::from_u128(self.width, ours),
                    "{} at {address}: expected iapyx's recorded word for {}",
                    self.name,
                    record.reason
                );
                assert_ne!(
                    ours, theirs,
                    "redundant difference at {address} in {}",
                    self.name
                );
                *word = Vec4::from_u128(self.width, theirs);
            }
        }
        words
    }

    /// The text `$writememh` or `$writememb` writes for `words`.
    pub fn written(&self, words: &[Vec4]) -> String {
        write(words, self.addresses().0, self.base, None, None).0
    }

    /// The path as a Verilog string literal.
    fn quoted(path: &Path) -> String {
        format!("\"{}\"", path.display())
    }

    /// The call as the testbench writes it, on the memory `name`.
    pub fn task(&self, path: &Path, name: &str) -> String {
        let task = match self.base {
            Base::Binary => "readmemb",
            Base::Hex => "readmemh",
        };
        let mut call = format!("${task}({}, {name}", Self::quoted(path));
        if let Some(start) = self.start {
            call.push_str(&format!(", {start}"));
        }
        if let Some(finish) = self.finish {
            call.push_str(&format!(", {finish}"));
        }
        call.push_str(");");
        call
    }

    /// The writer as the testbench writes it, on the memory `name`.
    pub fn writer(&self, path: &Path, name: &str) -> String {
        let task = match self.base {
            Base::Binary => "writememb",
            Base::Hex => "writememh",
        };
        format!("${task}({}, {name});", Self::quoted(path))
    }

    /// The statements that preload the memory `name`, load it from `path`
    /// and print every word, each on its own line.
    pub fn body(&self, index: usize, name: &str, dir: &Path, indent: &str) -> String {
        let (low, high) = self.addresses();
        let mut out = String::new();
        for address in low..=high {
            let value = self.preload(address);
            out.push_str(&format!(
                "{indent}{name}[{address}] = {};\n",
                self.literal(&value)
            ));
        }
        out.push_str(&format!(
            "{indent}{}\n",
            self.task(&self.file(dir, index), name)
        ));
        for address in low..=high {
            out.push_str(&format!(
                "{indent}$display(\"R {index} {address} %b\", {name}[{address}]);\n"
            ));
        }
        out.push_str(&format!(
            "{indent}{}\n",
            self.writer(&Self::output(index), name)
        ));
        out
    }
}

/// The reasons a case differs in Verilator.
pub mod differs {
    pub const CALL_RANGE: &str =
        "an `@` address outside the range of the call, inside the memory: Verilator loads it";
    pub const PAST_FINISH: &str =
        "a word past the finish address of the call, inside the memory: Verilator loads it";
    pub const BARE_AT: &str = "a bare `@`: Verilator reads it as no address and goes on";
    pub const UNDERSCORE: &str = "`_` in an address: Verilator skips it";
    pub const SLASH: &str = "a stray `/`: Verilator skips it and goes on";
}

/// The reason a case differs in Icarus Verilog.
pub mod icarus {
    pub const WRAPPED_ADDRESS: &str =
        "an `@` address above 2^63 in a memory with negative addresses: Icarus Verilog wraps \
         it to 64 bits and reads it as signed";
}

/// The reasons Verilator stops its run.
pub mod stops {
    pub const PAST_END: &str = "a word past the last address it may take";
    pub const ADDRESS: &str = "an address outside the memory";
    pub const CALL: &str = "an address of the call outside the memory";
    pub const DIGIT: &str = "a character that is not a digit of the base";
    pub const NEGATIVE: &str = "a range with a negative address";
    pub const UNKNOWN_ADDRESS: &str = "an unknown digit in an address";
}

pub(super) fn outside_call_range() -> Case {
    hex("an address outside the range of the call", "@0 11 @3 22")
        .call(Some(1), Some(2))
        .differs(
            "verilator",
            differs::CALL_RANGE,
            &[(0, 0x5a, 0x11), (3, 0x59, 0x22)],
        )
}

/// Every case, in the order the testbench numbers them.
pub fn cases() -> Vec<Case> {
    let four = (0, 3);
    vec![
        // The format of the file.
        hex("all four addresses", "11 22 33 44"),
        hex("fewer words than addresses", "11 22"),
        hex("a descending range", "11 22").with_range((3, 0)),
        hex("a range that does not start at zero", "11 22").with_range((4, 7)),
        hex("a descending range that does not start at zero", "11 22").with_range((7, 4)),
        hex("an empty file", ""),
        hex(
            "comments",
            "// a line\n/* a\nblock */\n11 // to the end\n/* one more */ 22\n",
        ),
        hex("white space", "11\t22\r\n33\u{c}44"),
        hex("underscores", "_11 2_2 33_ 4_4"),
        hex("capital letters", "AB cd eF 0x"),
        hex("unknown digits", "x1 Z2 1x zz"),
        hex("wider words", "1ff 2_33 0444 0000_00ff"),
        case("short words", four, 32, Base::Hex, "1 f 7f x".to_owned()),
        binary("binary digits", "0001_0001 1x0X 0000z0z 10101010"),
        case(
            "short binary words",
            four,
            12,
            Base::Binary,
            "1 1010 x1 z".to_owned(),
        ),
        case(
            "a hexadecimal address in a binary file",
            (0, 15),
            8,
            Base::Binary,
            "@a 1010".to_owned(),
        ),
        case("one bit", four, 1, Base::Hex, "1 0 x z".to_owned()),
        case(
            "33 bits",
            four,
            33,
            Base::Hex,
            "155555555 1ffffffff x0000000 z".to_owned(),
        ),
        case(
            "128 bits",
            (0, 1),
            128,
            Base::Hex,
            format!("{} {}", "deadbeef".repeat(4), "x".repeat(32)),
        ),
        hex("a two-state element", "x1 z2 1x zz").two_state(),
        case(
            "a two-state element from a binary file",
            four,
            4,
            Base::Binary,
            "x1z0 1_0 zzzz x".to_owned(),
        )
        .two_state(),
        hex("addresses", "@2 11 @0 22 @3 33"),
        hex("one word after an address", "@1 11"),
        hex("an address the memory does not have", "@211"),
        hex("an address at the end of the file", "11 22 @"),
        hex(
            "a comment the file does not close",
            "11 22 /* never closed\n33 44\n",
        ),
        hex("a character that is not a digit", "11 # 22 33"),
        hex("a comment inside a comment", "11 /* a /* b */ 22"),
        // The addresses of the call.
        hex("a start address", "11 22 33").call(Some(1), None),
        hex("a start address and few words", "11").call(Some(1), None),
        hex("a start and a finish", "11 22").call(Some(1), Some(2)),
        hex("a start above the finish", "11 22 33 44").call(Some(3), Some(0)),
        hex("a start above the finish and few words", "11 22").call(Some(3), Some(0)),
        hex("an address in a descending load", "11 @1 22 33").call(Some(3), Some(0)),
        hex("addresses that go up in a descending load", "@2 11 @1 22").call(Some(3), Some(0)),
        hex(
            "addresses out of order in a descending load",
            "@2 11 @3 22 @1 33",
        )
        .call(Some(3), Some(0)),
        hex("a start equal to the finish", "11").call(Some(2), Some(2)),
        hex("the whole range from the call", "11 22 33 44").call(Some(0), Some(3)),
        hex("an address above the start", "@3 11").call(Some(1), None),
        hex("an address inside the range of the call", "@2 11 @1 22").call(Some(1), Some(2)),
        case(
            "a descending range and call",
            (7, 4),
            8,
            Base::Hex,
            "11 22 33 44".to_owned(),
        )
        .call(Some(7), Some(4)),
        case(
            "a call inside a range that does not start at zero",
            (4, 7),
            8,
            Base::Hex,
            "11 22".to_owned(),
        )
        .call(Some(5), Some(6)),
        // Where Verilator loads something else.
        outside_call_range(),
        hex("an address below the start of the call", "@0 11")
            .call(Some(1), None)
            .differs("verilator", differs::CALL_RANGE, &[(0, 0x5a, 0x11)]),
        hex("a word past the finish of the call", "@2 11 22")
            .call(Some(1), Some(2))
            .differs("verilator", differs::PAST_FINISH, &[(3, 0x59, 0x22)]),
        hex("an address that nothing follows", "@ 2 11 22").differs(
            "verilator",
            differs::BARE_AT,
            &[(0, 0x5a, 0x02), (1, 0x5b, 0x11), (2, 0x58, 0x22)],
        ),
        hex(
            "a comment after an address sign",
            "11 @/*a*/2 22 @3/*b*/\n33",
        )
        .differs(
            "verilator",
            differs::BARE_AT,
            &[(0, 0x11, 0x02), (1, 0x5b, 0x22), (3, 0x59, 0x33)],
        ),
        hex("an underscore in an address", "@_2 11 @1_ 22").differs(
            "verilator",
            differs::UNDERSCORE,
            &[(1, 0x5b, 0x22), (2, 0x58, 0x11)],
        ),
        hex("a slash", "11/1 22").differs(
            "verilator",
            differs::SLASH,
            &[(1, 0x5b, 0x01), (2, 0x58, 0x22)],
        ),
        // Where Verilator stops its run.
        hex("more words than addresses", "11 22 33 44 55").stops("verilator", stops::PAST_END),
        hex("more words than the call holds", "11 22 33 44")
            .call(Some(1), None)
            .stops("verilator", stops::PAST_END),
        hex(
            "more words than the range of the call holds",
            "11 22 33 44 55",
        )
        .call(Some(1), Some(2))
        .stops("verilator", stops::PAST_END),
        hex("a word past the end after an address", "@3 11 22").stops("verilator", stops::PAST_END),
        hex("an address outside the memory", "@9 11 22").stops("verilator", stops::ADDRESS),
        hex("an address outside the memory after a word", "11 @9 22")
            .stops("verilator", stops::ADDRESS),
        hex("an address no memory can have", "@ffffffffffffffff 11")
            .stops("verilator", stops::ADDRESS),
        hex("a start address outside the memory", "11 22")
            .call(Some(9), None)
            .stops("verilator", stops::CALL),
        hex("a finish address outside the memory", "11 22 33")
            .call(Some(2), Some(9))
            .stops("verilator", stops::CALL),
        hex("a digit that is not hexadecimal", "11 g4 33").stops("verilator", stops::DIGIT),
        binary("a digit that is not binary", "1011 2001 11").stops("verilator", stops::DIGIT),
        hex("a question mark", "x1 ?2").stops("verilator", stops::DIGIT),
        hex("a star", "11 */ 22").stops("verilator", stops::DIGIT),
        hex("an unknown digit in an address", "@x 11").stops("verilator", stops::UNKNOWN_ADDRESS),
        hex("negative addresses", "11 22")
            .with_range((-2, 1))
            .stops("verilator", stops::NEGATIVE),
        hex(
            "an address above 2^63 in a memory with negative addresses",
            "@fffffffffffffffe 11",
        )
        .with_range((-2, 1))
        .differs("iverilog", icarus::WRAPPED_ADDRESS, &[(-2, 0xa4, 0x11)])
        .stops("verilator", stops::NEGATIVE),
    ]
}
