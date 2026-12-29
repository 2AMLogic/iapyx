//! Compare signed results and post-call seed bits against both pinned simulators.
#[path = "random/cases.rs"]
mod cases;
mod differential_common;
#[path = "../../tools/oracle/iverilog.rs"]
mod iverilog;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;
#[path = "../../tools/oracle/verilator.rs"]
mod verilator;

use std::fmt::Write;
use std::path::Path;

use cases::{pairs, parse_pair, CALLS, EDGES, SEEDS};
use iapyx::random::{Distribution, Distribution::*};

fn expression(call: Distribution) -> String {
    match call {
        Random => "$random(seed)".into(),
        Uniform { start, end } => format!("$dist_uniform(seed, {start}, {end})"),
        Normal { mean, deviation } => format!("$dist_normal(seed, {mean}, {deviation})"),
        Exponential { mean } => format!("$dist_exponential(seed, {mean})"),
        Poisson { mean } => format!("$dist_poisson(seed, {mean})"),
        ChiSquare { degrees } => format!("$dist_chi_square(seed, {degrees})"),
        T { degrees } => format!("$dist_t(seed, {degrees})"),
        Erlang { stages, mean } => format!("$dist_erlang(seed, {stages}, {mean})"),
    }
}

fn streams() -> impl Iterator<Item = (Distribution, u32, usize)> {
    CALLS
        .into_iter()
        .flat_map(|call| SEEDS.map(|seed| (call, seed, 128)))
        .chain(EDGES.iter().map(|&(call, ..)| (call, 1, 1)))
}

fn module() -> String {
    let mut source = String::from("module bench; integer seed, value; initial begin\n");
    for (call, seed, count) in streams() {
        writeln!(source, "seed = 32'h{seed:08x}; repeat ({count}) begin").unwrap();
        writeln!(source, "  value = {};", expression(call)).unwrap();
        source.push_str("  $display(\"R %0d/%08x\", value, seed);\nend\n");
    }
    source.push_str("$finish; end endmodule\n");
    source
}

#[test]
fn returned_integer_and_next_seed() {
    let scratch = scratch::Scratch::new("iapyx-random", "differential");
    let dir = scratch.path();
    let source = module();
    for (name, _, version) in differential_common::references() {
        eprintln!("{version}");
        let output = if name == "iverilog" {
            iverilog::run(dir, "bench", &source, 10)
        } else {
            verilator::run(
                dir,
                "bench",
                "sv",
                &source,
                &dir.join("obj"),
                Path::new("bench"),
            )
        };
        let mut actual = output
            .lines()
            .filter_map(|line| line.strip_prefix("R "))
            .map(parse_pair);
        let mut vendor = pairs(include_str!("random/verilator-random.txt"));
        for (call, initial, count) in streams() {
            let mut seed = initial;
            for index in 0..count {
                let result = call.sample(&mut seed).value;
                let expected = if name == "verilator" && call == Random {
                    vendor.next().expect("recorded Verilator $random call")
                } else {
                    (result, seed)
                };
                assert_eq!(
                    actual.next(),
                    Some(expected),
                    "{name} {call:?} from {initial:08x}, draw {index}"
                );
            }
        }
        assert_eq!(actual.next(), None, "unexpected records from {name}");
        if name == "verilator" {
            assert_eq!(vendor.next(), None);
        }
    }
}
