//! The comparison rules of `docs/comparison.md`: a run compared with
//! itself passes, a perturbed copy fails naming signal and time, the order
//! of events within one time is not compared, logs are compared under the
//! normalisation list, and exit status and `$finish` time are compared.

use result_compare::value::{Bit, Value};
use result_compare::{finish, text, vcd, waveform, Inputs};
use std::path::PathBuf;

const HEAD: &str = "\
$timescale 1ps $end
$scope module tb $end
$var wire 1 ! clk $end
$var reg 4 \" q [3:0] $end
$scope module dut $end
$var reg 4 % q [3:0] $end
$upscope $end
$upscope $end
$enddefinitions $end
";

fn dump(changes: &str) -> vcd::Dump {
    vcd::parse(&format!("{HEAD}{changes}")).expect("the dump parses")
}

fn options(intersection: bool, known_only: bool) -> waveform::Options {
    waveform::Options {
        intersection,
        known_only,
    }
}

fn value_divergence(
    result: Result<waveform::Summary, waveform::Divergence>,
) -> waveform::Divergence {
    match result.expect_err("the dumps diverge") {
        divergence @ waveform::Divergence::Value { .. } => divergence,
        other => panic!("expected a value divergence, got {other:?}"),
    }
}

const COUNTER: &str = "\
#0
$dumpvars
0!
bx %
bx \"
$end
#5000
1!
b0 %
b0 \"
#10000
0!
#15000
1!
b1 %
b1 \"
#20000
0!
#25000
1!
b10 %
b10 \"
";

#[test]
fn a_run_compared_with_itself_passes() {
    let reference = dump(COUNTER);
    let summary = waveform::compare(&reference, &reference, options(false, false)).expect("equal");
    assert_eq!(summary.signals, 3);
    assert_eq!(summary.time_steps, 6);
    assert_eq!(summary.first_time, Some(0));
    assert_eq!(summary.last_time, Some(25000 * 1000));
    assert!(summary.only_in_reference.is_empty() && summary.only_in_actual.is_empty());
}

#[test]
fn a_perturbed_value_fails_naming_the_signal_and_the_time() {
    let reference = dump(COUNTER);
    let actual = dump(&COUNTER.replacen("b10 %", "b11 %", 1));
    match value_divergence(waveform::compare(
        &reference,
        &actual,
        options(false, false),
    )) {
        waveform::Divergence::Value {
            time,
            path,
            reference: left,
            actual: right,
        } => {
            assert_eq!(time, 25_000_000);
            assert_eq!(path, "tb.dut.q");
            assert_eq!(left, "0010");
            assert_eq!(right, "0011");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        waveform::format_time(25_000_000, reference.timescale),
        "25000 (1ps)"
    );
}

#[test]
fn a_change_moved_to_another_time_fails_at_the_first_time_it_differs() {
    let reference = dump(COUNTER);
    let actual = dump(&COUNTER.replace("#25000", "#30000"));
    match value_divergence(waveform::compare(
        &reference,
        &actual,
        options(false, false),
    )) {
        waveform::Divergence::Value {
            time,
            path,
            reference: left,
            actual: right,
        } => {
            assert_eq!(time, 25_000_000);
            assert_eq!(path, "tb.clk");
            assert_eq!(left, "1");
            assert_eq!(right, "0");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_signal_missing_from_one_dump_fails_naming_it() {
    let reference = dump(COUNTER);
    let head = HEAD.replace("$var reg 4 % q [3:0] $end\n", "");
    let changes = COUNTER
        .lines()
        .filter(|line| !line.ends_with(" %"))
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    let actual = vcd::parse(&format!("{head}{changes}")).expect("the dump parses");
    match waveform::compare(&reference, &actual, options(false, false)).expect_err("diverges") {
        waveform::Divergence::SignalSet {
            only_in_reference,
            only_in_actual,
        } => {
            assert_eq!(only_in_reference, ["tb.dut.q"]);
            assert!(only_in_actual.is_empty());
        }
        other => panic!("{other:?}"),
    }
    let summary = waveform::compare(&reference, &actual, options(true, false))
        .expect("the common signals are compared");
    assert_eq!(summary.signals, 2);
    assert_eq!(summary.only_in_reference, ["tb.dut.q"]);
}

#[test]
fn a_signal_declared_differently_fails_naming_the_declaration() {
    let reference = dump(COUNTER);
    let actual = vcd::parse(&format!(
        "{}{}",
        HEAD.replace("$var reg 4 %", "$var reg 8 %"),
        COUNTER
            .replace("b0 %", "b00000000 %")
            .replace("b1 %", "b00000001 %")
            .replace("b10 %", "b00000010 %")
    ))
    .expect("the dump parses");
    match waveform::compare(&reference, &actual, options(false, false)).expect_err("diverges") {
        waveform::Divergence::Declaration {
            path,
            reference: left,
            actual: right,
        } => {
            assert_eq!(path, "tb.dut.q");
            assert_eq!(left, "4 bits");
            assert_eq!(right, "8 bits");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_order_of_events_within_one_time_is_not_compared() {
    let reference = dump("#0\n$dumpvars\n0!\nbx %\n$end\n#5\n1!\nb1 %\nb11 %\n#10\n0!\nb111 %\n");
    let actual = dump("#0\n$dumpvars\n0!\nbx %\n$end\n#5\nb1 %\n1!\nb11 %\n#10\nb111 %\n0!\n");
    let reordered = dump("#0\n$dumpvars\n0!\nbx %\n$end\n#5\nb11 %\n1!\n#10\nb111 %\n0!\n");
    for other in [&actual, &reordered] {
        let summary = waveform::compare(&reference, other, options(false, false))
            .expect("the end of each time step agrees");
        assert_eq!(summary.time_steps, 3);
    }
    let glitch =
        dump("#0\n$dumpvars\n0!\nbx %\n$end\n#5\n1!\nb1 %\nb10 %\nb11 %\n#10\n0!\nb111 %\n");
    waveform::compare(&reference, &glitch, options(false, false))
        .expect("an intermediate value is not compared");
    let different_end =
        dump("#0\n$dumpvars\n0!\nbx %\n$end\n#5\nb1 %\n1!\nb110 %\n#10\nb111 %\n0!\n");
    match value_divergence(waveform::compare(
        &reference,
        &different_end,
        options(false, false),
    )) {
        waveform::Divergence::Value { time, path, .. } => {
            assert_eq!(time, 5_000);
            assert_eq!(path, "tb.dut.q");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_different_timescale_is_compared_in_one_time() {
    let reference = dump("#0\n$dumpvars\n0!\nbx %\nbx \"\n$end\n#5000\n1!\nb1 %\nb1 \"\n");
    let in_10ps = |changes: &str| {
        vcd::parse(&format!("{}{changes}", HEAD.replace("1ps", "10ps"))).expect("the dump parses")
    };
    let actual = in_10ps("#0\n$dumpvars\n0!\nbx %\nbx \"\n$end\n#500\n1!\nb1 %\nb1 \"\n");
    waveform::compare(
        &reference,
        &in_10ps("#0\n$dumpvars\n0!\nbx %\nbx \"\n$end\n#5000\n1!\nb1 %\nb1 \"\n"),
        options(false, false),
    )
    .expect_err("5000 ticks of 10ps is not 5000 of 1ps");
    let summary = waveform::compare(&reference, &actual, options(false, false))
        .expect("5000 ps is 500 of 10 ps");
    assert_eq!(summary.last_time, Some(5_000_000));
}

#[test]
fn known_only_skips_a_signal_while_the_reference_holds_an_unknown_bit() {
    let reference = dump(COUNTER);
    let two_state = dump(&COUNTER.replace("bx %", "b0 %").replace("bx \"", "b0 \""));
    match value_divergence(waveform::compare(
        &reference,
        &two_state,
        options(false, false),
    )) {
        waveform::Divergence::Value { time, path, .. } => {
            assert_eq!(time, 0);
            assert_eq!(path, "tb.q");
        }
        other => panic!("{other:?}"),
    }
    waveform::compare(&reference, &two_state, options(false, true))
        .expect("the known values agree");
    let later = dump(&COUNTER.replace("b1 %", "b0 %"));
    match value_divergence(waveform::compare(&reference, &later, options(false, true))) {
        waveform::Divergence::Value {
            time,
            path,
            reference: left,
            actual: right,
        } => {
            assert_eq!(time, 15_000_000);
            assert_eq!(path, "tb.dut.q");
            assert_eq!((left.as_str(), right.as_str()), ("0001", "0000"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_signal_the_actual_never_takes_a_value_for_fails() {
    let reference = dump(COUNTER);
    let actual = dump(
        &COUNTER
            .lines()
            .filter(|line| !line.ends_with(" \""))
            .map(|s| format!("{s}\n"))
            .collect::<String>(),
    );
    match value_divergence(waveform::compare(
        &reference,
        &actual,
        options(false, false),
    )) {
        waveform::Divergence::Value {
            time,
            path,
            reference: left,
            actual: right,
        } => {
            assert_eq!(time, 0);
            assert_eq!(path, "tb.q");
            assert_eq!(left, "xxxx");
            assert_eq!(right, "no value");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn reals_and_strings_compare_by_value() {
    let text = "$timescale 1ns $end\n$scope module m $end\n$var real 1 # r $end\n$var string 1 ! s $end\n$upscope $end\n$enddefinitions $end\n#0\nr1.50 #\nsa !\n#1\nr2.5e0 #\nsb !\n";
    let reference = vcd::parse(text).expect("parses");
    let actual =
        vcd::parse(&text.replace("r1.50", "r1.5").replace("r2.5e0", "r2.5")).expect("parses");
    waveform::compare(&reference, &actual, options(false, false))
        .expect("the same numbers and strings");
    let other = vcd::parse(&text.replace("r2.5e0", "r2.6")).expect("parses");
    match value_divergence(waveform::compare(&reference, &other, options(false, false))) {
        waveform::Divergence::Value {
            path,
            reference: left,
            actual: right,
            ..
        } => {
            assert_eq!(path, "m.r");
            assert_eq!((left.as_str(), right.as_str()), ("2.5", "2.6"));
        }
        other => panic!("{other:?}"),
    }
    let bits: Value = Value::Bits(vec![Bit::One]);
    assert_eq!(bits.display(), "1");
}

const LOG: &str = "start t=0\nq=6 at 82000 r=3.500000\nVCD info: dumpfile dump.vcd opened for output.\n../tb.v:15: $finish called at 82000 (1ps)\n";

#[test]
fn the_log_normalisation_list() {
    let options = text::Options::default();
    assert_eq!(text::compare(LOG, LOG, &options).expect("equal"), 2);
    let crlf = "start t=0  \r\nq=6 at 82000 r=3.500000\r\n\r\n\r\n";
    assert_eq!(text::compare(LOG, crlf, &options).expect("equal"), 2);
    let strict = text::Options {
        normalisations: Vec::new(),
        ignored: Vec::new(),
        replacements: Vec::new(),
    };
    text::compare(LOG, crlf, &strict).expect_err("byte for byte they differ");
    let verilator = "start t=0\nq=6 at 82000 r=3.500000\n- ../tb.v:15: Verilog $finish\n- Verilator: $finish at 82ns; walltime 0.000 s\n";
    assert_eq!(text::compare(LOG, verilator, &options).expect("equal"), 2);
    let kept = text::Options {
        normalisations: vec![text::Normalisation::LineEndings],
        ..Default::default()
    };
    text::compare(LOG, verilator, &kept).expect_err("the simulator lines differ");
}

#[test]
fn a_perturbed_log_line_fails_naming_the_line() {
    let options = text::Options::default();
    let actual = LOG.replace("q=6", "q=5");
    let text::Divergence {
        line,
        reference,
        actual,
    } = text::compare(LOG, &actual, &options).expect_err("diverges");
    assert_eq!(line, 2);
    assert_eq!(reference.as_deref(), Some("q=6 at 82000 r=3.500000"));
    assert_eq!(actual.as_deref(), Some("q=5 at 82000 r=3.500000"));
    let text::Divergence { line, actual, .. } =
        text::compare(LOG, &LOG.replace("q=6 at 82000 r=3.500000\n", ""), &options)
            .expect_err("diverges");
    assert_eq!(line, 2);
    assert_eq!(actual, None);
}

#[test]
fn ignored_lines_and_replacements() {
    let options = text::Options {
        ignored: vec!["elapsed".to_string()],
        replacements: vec![
            ("/build/icarus".to_string(), "<build>".to_string()),
            ("/build/verilator".to_string(), "<build>".to_string()),
        ],
        ..Default::default()
    };
    let reference = "loaded /build/icarus/top.vvp in 3 ms\nelapsed 0.1 s\n";
    let actual = "loaded /build/verilator/top.vvp in 3 ms\nelapsed 0.2 s\n";
    assert_eq!(
        text::compare(reference, actual, &options).expect("equal"),
        1
    );
}

#[test]
fn the_finish_time_is_read_from_what_the_simulators_print() {
    let icarus = finish::from_log("../tb.v:15: $finish called at 82000 (1ps)\n").expect("a time");
    let verilator =
        finish::from_log("- Verilator: $finish at 82ns; walltime 0.000 s\n").expect("a time");
    assert_eq!(icarus.femtoseconds, 82_000_000);
    assert_eq!(icarus.slack, 0);
    assert_eq!(verilator.femtoseconds, 82_000_000);
    assert_eq!(verilator.slack, 500_000);
    // A scaled precision is a multiplier on the unit: 1100 (10ps) is 11 ns.
    let scaled = finish::from_log("tb.v:9: $finish called at 1100 (10ps)\n").expect("a time");
    assert_eq!(scaled.femtoseconds, 11_000_000);
    assert_eq!(scaled.slack, 0);
    let coarse = finish::from_log("tb.v:9: $finish called at 110 (100ps)\n").expect("a time");
    assert_eq!(coarse.femtoseconds, 11_000_000);
    assert_eq!(
        finish::from_log("tb.v:9: $finish called at 11000 (1ps)\n")
            .expect("a time")
            .femtoseconds,
        11_000_000
    );
    assert_eq!(finish::from_log("start t=0\n"), None);
    let half = finish::from_log("- Verilator: $finish at 1.5ns;\n").expect("a time");
    assert_eq!(half.femtoseconds, 1_500_000);
}

#[test]
fn a_run_compares_all_three_artifacts() {
    let dir = std::env::temp_dir().join(format!("result-compare-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let write = |name: &str, body: &str| {
        let path = dir.join(name);
        std::fs::write(&path, body).expect("the file is written");
        path
    };
    let vcd = format!("{HEAD}{COUNTER}");
    let reference_vcd = write("reference.vcd", &vcd);
    let actual_vcd = write("actual.vcd", &vcd);
    let reference_log = write("reference.log", LOG);
    let actual_log = write("actual.log", LOG);
    let inputs = Inputs {
        vcd: Some((reference_vcd.clone(), actual_vcd.clone())),
        log: Some((reference_log.clone(), actual_log.clone())),
        exit: Some((0, 0)),
        ..Default::default()
    };
    let report = result_compare::compare(&inputs).expect("the files are read");
    assert!(report.equal(), "{:?}", report.divergences);
    assert_eq!(report.lines, Some(2));
    assert_eq!(report.exit, Some((0, 0)));
    let perturbed = Inputs {
        vcd: Some((
            reference_vcd,
            write("perturbed.vcd", &vcd.replace("b10 %", "b11 %")),
        )),
        log: Some((
            reference_log,
            write("perturbed.log", &LOG.replace("q=6", "q=5")),
        )),
        exit: Some((0, 1)),
        ..Default::default()
    };
    let report = result_compare::compare(&perturbed).expect("the files are read");
    let aspects: Vec<&str> = report.divergences.iter().map(|d| d.aspect).collect();
    assert_eq!(aspects, ["waveform", "output text", "exit status"]);
    assert!(
        report.divergences[0]
            .message
            .contains("tb.dut.q at time 25000 (1ps)"),
        "{}",
        report.divergences[0].message
    );
    assert!(
        report.divergences[1].message.contains("line 2"),
        "{}",
        report.divergences[1].message
    );
    let missing = result_compare::compare(&Inputs {
        vcd: Some((dir.join("missing.vcd"), actual_vcd)),
        ..Default::default()
    });
    assert!(missing.is_err());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_rounded_finish_print_is_compared_to_within_its_unit() {
    let icarus = finish::from_log("tb.v:50: $finish called at 10060000 (1ps)\n").expect("a time");
    assert_eq!((icarus.femtoseconds, icarus.slack), (10_060_000_000, 0));
    let verilator =
        finish::from_log("- Verilator: $finish at 10us; walltime 0.001 s\n").expect("a time");
    assert_eq!(verilator.slack, 500_000_000);
    let dir = std::env::temp_dir().join(format!("result-compare-finish-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let write = |name: &str, body: &str| {
        let path = dir.join(name);
        std::fs::write(&path, body).expect("the log is written");
        path
    };
    let reference = write(
        "reference.log",
        "tb.v:50: $finish called at 10060000 (1ps)\n",
    );
    let rounded = write("rounded.log", "- Verilator: $finish at 10us;\n");
    let later = write("later.log", "tb.v:50: $finish called at 10200000 (1ps)\n");
    let inputs = |actual: PathBuf| Inputs {
        log: Some((reference.clone(), actual)),
        ..Default::default()
    };
    assert!(result_compare::compare(&inputs(rounded))
        .expect("read")
        .equal());
    let report = result_compare::compare(&inputs(later)).expect("read");
    assert_eq!(report.divergences[0].aspect, "$finish time");
    std::fs::remove_dir_all(&dir).ok();
}
