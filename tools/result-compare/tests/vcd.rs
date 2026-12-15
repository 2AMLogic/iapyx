//! The VCD reader, on dumps written here in the syntax of IEEE 1364-2005
//! clause 18 and on dumps cut from the real references' habits.

use result_compare::value::{Bit, Value};
use result_compare::vcd::{self, TimeUnit, Timescale, VarKind};

pub const COUNTER: &str = "\
$date today $end
$timescale 1ps $end
$scope module tb $end
$var wire 1 ! clk $end
$var reg 4 \" q [3:0] $end
$var real 1 # r $end
$var integer 32 $ count [31:0] $end
$scope module dut $end
$var wire 1 ! clk $end
$var wire 4 % data [3:0] $end
$upscope $end
$upscope $end
$enddefinitions $end
#0
$dumpvars
0!
bx \"
r1.5 #
b0 $
bx %
$end
#5000
1\"
b10 \"
b101 $
b1 %
r2 #
0!
";

fn bits(text: &str) -> Value {
    Value::Bits(
        text.chars()
            .map(|c| Bit::parse(c).expect("four-state"))
            .collect(),
    )
}

fn change(dump: &vcd::Dump, step: usize, path: &str) -> Value {
    let index = dump.index_of(path).expect("the signal is declared");
    dump.steps[step]
        .changes
        .iter()
        .rev()
        .find(|(variable, _)| *variable == index)
        .map(|(_, value)| value.clone())
        .expect("the signal changes in the step")
}

#[test]
fn the_declarations_give_each_signal_its_path_kind_and_width() {
    let dump = vcd::parse(COUNTER).expect("the dump parses");
    assert_eq!(
        dump.timescale,
        Timescale {
            number: 1,
            unit: TimeUnit::Ps
        }
    );
    let paths: Vec<&str> = dump.variables.iter().map(|v| v.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "tb.clk",
            "tb.q",
            "tb.r",
            "tb.count",
            "tb.dut.clk",
            "tb.dut.data"
        ]
    );
    assert_eq!(dump.variables[1].kind, VarKind::Bits);
    assert_eq!(dump.variables[1].width, 4);
    assert_eq!(dump.variables[2].kind, VarKind::Real);
    assert_eq!(dump.variables[3].width, 32);
}

#[test]
fn the_value_changes_are_read_at_their_time_in_file_order() {
    let dump = vcd::parse(COUNTER).expect("the dump parses");
    assert_eq!(dump.steps.len(), 2);
    assert_eq!(dump.steps[0].time, 0);
    assert_eq!(dump.steps[1].time, 5000);
    assert_eq!(change(&dump, 0, "tb.clk"), bits("0"));
    assert_eq!(change(&dump, 0, "tb.q"), bits("xxxx"));
    assert_eq!(change(&dump, 0, "tb.r"), Value::Real(1.5));
    assert_eq!(change(&dump, 1, "tb.q"), bits("0010"));
    assert_eq!(change(&dump, 1, "tb.clk"), bits("0"));
    let order: Vec<usize> = dump.steps[1]
        .changes
        .iter()
        .map(|(variable, _)| *variable)
        .collect();
    assert_eq!(order.first(), Some(&dump.index_of("tb.q").unwrap()));
}

#[test]
fn one_identifier_code_under_two_names_changes_both() {
    let dump = vcd::parse(COUNTER).expect("the dump parses");
    assert_eq!(change(&dump, 1, "tb.dut.clk"), bits("0"));
    assert_eq!(change(&dump, 1, "tb.clk"), bits("0"));
}

#[test]
fn a_short_vector_is_padded_with_its_leading_character() {
    let dump = vcd::parse(COUNTER).expect("the dump parses");
    assert_eq!(change(&dump, 0, "tb.q"), bits("xxxx"));
    assert_eq!(change(&dump, 0, "tb.dut.data"), bits("xxxx"));
    assert_eq!(
        change(&dump, 0, "tb.count"),
        bits("00000000000000000000000000000000")
    );
    assert_eq!(change(&dump, 1, "tb.dut.data"), bits("0001"));
}

#[test]
fn the_timescale_accepts_a_space_and_every_unit() {
    let base = "$timescale {} $end\n$scope module m $end\n$var wire 1 ! a $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n";
    for (written, expected) in [
        (
            "10 ns",
            Timescale {
                number: 10,
                unit: TimeUnit::Ns,
            },
        ),
        (
            "100us",
            Timescale {
                number: 100,
                unit: TimeUnit::Us,
            },
        ),
        (
            "1fs",
            Timescale {
                number: 1,
                unit: TimeUnit::Fs,
            },
        ),
    ] {
        let dump = vcd::parse(&base.replace("{}", written)).expect("the dump parses");
        assert_eq!(dump.timescale, expected);
    }
}

#[test]
fn string_and_quoted_values_are_read_as_text() {
    let text = "\
$timescale 1ns $end
$scope module m $end
$var string 1 ! s $end
$var string 1 \" t $end
$upscope $end
$enddefinitions $end
#0
sHello !
s\"two words\" \"
#1
s\"a b\"
\"
";
    let dump = vcd::parse(text).expect("the dump parses");
    assert_eq!(change(&dump, 0, "m.s"), Value::Text("Hello".to_string()));
    assert_eq!(
        change(&dump, 0, "m.t"),
        Value::Text("two words".to_string())
    );
}

#[test]
fn dumpoff_dumpon_and_dumpall_blocks_are_value_changes() {
    let text = "\
$timescale 1ns $end
$scope module m $end
$var wire 1 ! a $end
$upscope $end
$enddefinitions $end
#0
$dumpvars
1!
$end
#5
$dumpoff
x!
$dumpoff
#10
$dumpon
1!
$end
#15
$dumpall
1!
$end
";
    let dump = vcd::parse(text).expect("the dump parses");
    assert_eq!(dump.steps.len(), 4);
    assert_eq!(change(&dump, 1, "m.a"), bits("x"));
    assert_eq!(change(&dump, 2, "m.a"), bits("1"));
}

#[test]
fn a_value_written_before_the_first_time_is_read_at_time_zero() {
    let text = "\
$timescale 1ns $end
$scope module m $end
$var wire 1 ! a $end
$var parameter 32 $ width $end
$upscope $end
$enddefinitions $end
$comment Show the parameter values. $end
$dumpall
b10100 $
$end
#0
$dumpvars
0!
$end
#5
1!
";
    let dump = vcd::parse(text).expect("the dump parses");
    assert_eq!(dump.steps.len(), 2);
    assert_eq!(
        change(&dump, 0, "m.width"),
        bits("00000000000000000000000000010100")
    );
    assert_eq!(change(&dump, 0, "m.a"), bits("0"));
    assert_eq!(change(&dump, 1, "m.a"), bits("1"));
}

#[test]
fn extra_tokens_after_a_name_and_tokens_beside_keywords_are_skipped() {
    let text = "\
$date
	Tue Dec 15 16:03:16 2026
$end
$version
	Icarus Verilog
$end
$comment Show the parameter values. $end
$timescale
	1ps
$end
$scope module m $end
$var wire 4 ! data [3:0] $end
$var wire 1 \" clk $port $end
$upscope $end
$enddefinitions $end
$comment after the definitions $end
#0
$dumpvars
b0000 !
0\"
$end
";
    let dump = vcd::parse(text).expect("the dump parses");
    assert_eq!(dump.variables[0].path, "m.data");
    assert_eq!(dump.variables[1].path, "m.clk");
    assert_eq!(change(&dump, 0, "m.data"), bits("0000"));
}

#[test]
fn malformed_dumps_are_refused_with_a_position() {
    let good = "$timescale 1ns $end\n$scope module m $end\n$var wire 1 ! a $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n";
    for text in [
        good.replace("$timescale 1ns $end\n", ""),
        format!("{good}#5\n1!\n#3\n0!\n"),
        good.replace("$upscope", "$unknown"),
        good.replace("0!\n", "0#\n"),
        good.replace("$var wire 1", "$var wire x"),
    ] {
        let error = vcd::parse(&text).expect_err("the dump is refused");
        assert!(error.line >= 1 && error.column >= 1, "{error}");
    }
    let error = vcd::parse(&good.replace("$timescale 1ns $end\n", "")).unwrap_err();
    assert!(error.message.contains("$timescale"), "{error}");
    let error = vcd::parse(&format!("{good}#5\n1!\n#3\n0!\n")).unwrap_err();
    assert!(error.message.contains("follows"), "{error}");
    let error = vcd::parse(&good.replace("$upscope", "$unknown")).unwrap_err();
    assert!(error.message.contains("unknown keyword"), "{error}");
    let error = vcd::parse(&good.replace("0!\n", "0#\n")).unwrap_err();
    assert!(error.message.contains("undeclared"), "{error}");
}

#[test]
fn upper_case_x_is_not_a_four_state_value() {
    let text = "$timescale 1ns $end\n$scope module m $end\n$var wire 1 ! a $end\n$upscope $end\n$enddefinitions $end\n#0\nbX !\n";
    let error = vcd::parse(text).expect_err("the extended format is not the four-state one");
    assert!(error.message.contains("not a vector value"), "{error}");
}

#[test]
fn a_vector_wider_than_its_declaration_is_refused() {
    let text = "$timescale 1ns $end\n$scope module m $end\n$var wire 2 ! a $end\n$upscope $end\n$enddefinitions $end\n#0\nb101 !\n";
    let error = vcd::parse(text).expect_err("the value is too wide");
    assert!(
        error.message.contains("2-bit variable given a 3-bit value"),
        "{error}"
    );
}
