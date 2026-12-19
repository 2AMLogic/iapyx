//! The `result-compare` command: its exit statuses and the divergence it
//! names.

mod common;

use common::{binary, run, write, Scratch, COUNTER, HEAD, LOG};
use std::process::Command;

#[test]
fn help_and_usage() {
    let help = run(&["--help"]);
    assert_eq!(help.status, 0);
    assert!(help.stdout.contains("--vcd"));
    let none = run(&[]);
    assert_eq!(none.status, 2);
    assert!(none.stderr.contains("nothing to compare"));
    let bad = run(&["--vcd", "a"]);
    assert_eq!(bad.status, 2);
    assert!(bad.stderr.contains("--vcd takes two"));
    let stray = run(&["--vcd", "a", "b", "c"]);
    assert_eq!(stray.status, 2);
    assert!(stray.stderr.contains("unexpected argument"));
    let exit_status = Command::new(binary())
        .args(["--vcd", "a", "b", "--exit", "0"])
        .output()
        .unwrap();
    assert_eq!(exit_status.status.code(), Some(2));
}

#[test]
fn a_run_compared_with_itself_exits_zero() {
    let dir = Scratch::new("result-compare", "cli");
    let vcd = write(dir.path(), "counter.vcd", &format!("{HEAD}{COUNTER}"));
    let log = write(dir.path(), "counter.log", LOG);
    let out = run(&[
        "--vcd",
        vcd.to_str().unwrap(),
        vcd.to_str().unwrap(),
        "--log",
        log.to_str().unwrap(),
        log.to_str().unwrap(),
        "--exit",
        "0",
        "0",
    ]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert_eq!(out.stdout, "equal: 3 signals over 6 time steps over 0 fs to 25000000 fs; 2 log lines; $finish at 82000 (1ps) and 82000 (1ps); exit status 0 and 0\n");
}

#[test]
fn a_perturbed_copy_exits_one_naming_the_signal_and_the_time() {
    let dir = Scratch::new("result-compare", "perturbed");
    let reference = write(dir.path(), "reference.vcd", &format!("{HEAD}{COUNTER}"));
    let perturbed = write(
        dir.path(),
        "perturbed.vcd",
        &format!("{HEAD}{}", COUNTER.replacen("b10 %", "b11 %", 1)),
    );
    let out = run(&[
        "--vcd",
        reference.to_str().unwrap(),
        perturbed.to_str().unwrap(),
    ]);
    assert_eq!(out.status, 1);
    assert_eq!(
        out.stdout,
        "divergence: waveform: tb.dut.q at time 25000 (1ps): reference 0010, actual 0011\n"
    );
    let every = run(&[
        "--all",
        "--vcd",
        reference.to_str().unwrap(),
        perturbed.to_str().unwrap(),
        "--exit",
        "0",
        "1",
    ]);
    assert_eq!(every.status, 1);
    assert_eq!(every.stdout.matches("divergence:").count(), 2);
    assert!(every
        .stdout
        .contains("divergence: exit status: reference 0, actual 1"));
    let first = run(&[
        "--vcd",
        reference.to_str().unwrap(),
        perturbed.to_str().unwrap(),
        "--exit",
        "0",
        "1",
    ]);
    assert_eq!(first.stdout.matches("divergence:").count(), 1);
}

#[test]
fn every_artifact_is_named_in_turn() {
    let dir = Scratch::new("result-compare", "artifacts");
    let vcd = write(dir.path(), "counter.vcd", &format!("{HEAD}{COUNTER}"));
    let reference = write(dir.path(), "reference.log", LOG);
    let actual = write(
        dir.path(),
        "actual.log",
        &LOG.replace("q=6", "q=5")
            .replace("82000 (1ps)", "80000 (1ps)"),
    );
    let out = run(&[
        "--vcd",
        vcd.to_str().unwrap(),
        vcd.to_str().unwrap(),
        "--log",
        reference.to_str().unwrap(),
        actual.to_str().unwrap(),
        "--exit",
        "0",
        "1",
        "--all",
    ]);
    assert_eq!(out.status, 1);
    assert_eq!(
        out.stdout,
        "divergence: output text: line 2: reference \"q=6 at 82000 r=3.500000\", actual \"q=5 at 82000 r=3.500000\"\ndivergence: $finish time: reference 82000 (1ps), actual 80000 (1ps)\ndivergence: exit status: reference 0, actual 1\n"
    );
    let json = run(&[
        "--json",
        "--vcd",
        vcd.to_str().unwrap(),
        vcd.to_str().unwrap(),
        "--exit",
        "0",
        "1",
    ]);
    assert_eq!(json.status, 1);
    assert!(
        json.stdout.starts_with("{\"equal\": false"),
        "{}",
        json.stdout
    );
    assert!(
        json.stdout
            .contains("\"aspect\": \"exit status\", \"message\": \"reference 0, actual 1\""),
        "{}",
        json.stdout
    );
}

#[test]
fn an_unreadable_or_malformed_file_exits_two() {
    let dir = Scratch::new("result-compare", "unreadable");
    let good = write(dir.path(), "counter.vcd", &format!("{HEAD}{COUNTER}"));
    let missing = run(&[
        "--vcd",
        good.to_str().unwrap(),
        dir.path().join("missing.vcd").to_str().unwrap(),
    ]);
    assert_eq!(missing.status, 2);
    assert!(missing.stderr.contains("missing.vcd"), "{}", missing.stderr);
    let malformed = write(dir.path(), "malformed.vcd", "$timescale 1ps $end\n#0\n0!\n");
    let out = run(&["--vcd", good.to_str().unwrap(), malformed.to_str().unwrap()]);
    assert_eq!(out.status, 2);
    assert!(
        out.stderr.contains("undeclared identifier code"),
        "{}",
        out.stderr
    );
    let empty = run(&[
        "--vcd",
        good.to_str().unwrap(),
        dir.path().join("empty.vcd").to_str().unwrap(),
    ]);
    assert_eq!(empty.status, 2);
    std::fs::write(dir.path().join("empty.vcd"), "").unwrap();
    let blank = run(&[
        "--vcd",
        good.to_str().unwrap(),
        dir.path().join("empty.vcd").to_str().unwrap(),
    ]);
    assert_eq!(blank.status, 2);
    assert!(blank.stderr.contains("$timescale"), "{}", blank.stderr);
}

#[test]
fn list_prints_the_signals_and_the_time_span() {
    let dir = Scratch::new("result-compare", "list");
    let vcd = write(dir.path(), "counter.vcd", &format!("{HEAD}{COUNTER}"));
    let out = run(&["--list", vcd.to_str().unwrap()]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        "tb.clk    1\ntb.q      4\ntb.dut.q  4\n3 signals, timescale 1ps, time 0 to 25000\n"
    );
    let mixed = run(&[
        "--list",
        vcd.to_str().unwrap(),
        "--vcd",
        vcd.to_str().unwrap(),
        vcd.to_str().unwrap(),
    ]);
    assert_eq!(mixed.status, 2);
}

#[test]
fn the_options_select_the_signals_and_the_lines() {
    let dir = Scratch::new("result-compare", "options");
    let reference = write(dir.path(), "reference.vcd", &format!("{HEAD}{COUNTER}"));
    let actual = write(
        dir.path(),
        "actual.vcd",
        &format!(
            "{}{COUNTER}",
            HEAD.replace(
                "$scope module dut $end\n",
                "$var wire 1 & extra $end\n$scope module dut $end\n"
            )
        ),
    );
    let strict = run(&[
        "--vcd",
        reference.to_str().unwrap(),
        actual.to_str().unwrap(),
    ]);
    assert_eq!(strict.status, 1);
    assert!(
        strict.stdout.contains("only in the actual: tb.extra"),
        "{}",
        strict.stdout
    );
    let common_only = run(&[
        "--intersection",
        "--vcd",
        reference.to_str().unwrap(),
        actual.to_str().unwrap(),
    ]);
    assert_eq!(common_only.status, 0, "{}", common_only.stdout);
    let log = write(dir.path(), "a.log", "x 1\n");
    let other = write(dir.path(), "b.log", "x 2\n");
    let kept = run(&[
        "--vcd",
        reference.to_str().unwrap(),
        reference.to_str().unwrap(),
        "--log",
        log.to_str().unwrap(),
        other.to_str().unwrap(),
    ]);
    assert_eq!(kept.status, 1);
    let ignored = run(&[
        "--vcd",
        reference.to_str().unwrap(),
        reference.to_str().unwrap(),
        "--log",
        log.to_str().unwrap(),
        other.to_str().unwrap(),
        "--ignore-line",
        "x ",
    ]);
    assert_eq!(ignored.status, 0, "{}", ignored.stdout);
    let replaced = run(&[
        "--vcd",
        reference.to_str().unwrap(),
        reference.to_str().unwrap(),
        "--log",
        log.to_str().unwrap(),
        other.to_str().unwrap(),
        "--replace",
        "2=1",
    ]);
    assert_eq!(replaced.status, 0);
}
