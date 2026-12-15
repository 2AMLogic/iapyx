//! Parse throughput on a large netlist.
//!
//! Run with `cargo bench -p iapyx-syntax --bench throughput`. The netlist
//! is generated here, deterministically, so the design is this file: a top
//! module instantiating `MODULES` copies of a register module with a
//! specify block and a reset, plus ten gate instances per copy. Every
//! figure is single-threaded, on one core, and printed with the machine
//! so a recorded number carries its context (docs/benchmarks.md).

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

/// Copies of the register module the top instantiates.
const MODULES: usize = 20_000;

/// The netlist, as text.
pub fn netlist(modules: usize) -> String {
    let mut out = String::with_capacity(modules * 400);
    out.push_str(
        "// A large synthetic netlist for parse throughput: module leaf is\n\
         // instantiated `modules` times, each with ten gates and a specify block.\n\
         `timescale 1ns / 1ps\n\
         module leaf #(parameter WIDTH = 8, parameter DEPTH = 4) (\n\
             input wire clk, input wire rst_n, input wire [WIDTH-1:0] d,\n\
             output reg [WIDTH-1:0] q, output wire [WIDTH-1:0] qn);\n\
           wire [WIDTH-1:0] d_n;\n\
           assign #1 d_n = ~d; /* inverted data */\n\
           always @(posedge clk or negedge rst_n)\n\
             if (!rst_n) q <= {WIDTH{1'b0}};\n\
             else q <= d;\n\
           assign qn = ~q;\n\
           specify\n\
             specparam tRise = 1:2:3, tFall = 2:3:4;\n\
             (clk => q) = (tRise, tFall);\n\
             (posedge clk => (q : d)) = (1, 2);\n\
             $setup(d, posedge clk, 1);\n\
           endspecify\n\
         endmodule\n\
         module top(input wire clk, input wire rst_n, input wire [7:0] d,\n\
             output wire [7:0] q);\n\
           wire [7:0] q_all [0:DEPTH-1];\n",
    );
    for index in 0..modules {
        let _ = write!(
            out,
            "  leaf #(.WIDTH(8), .DEPTH(4)) u{index} (.clk(clk), .rst_n(rst_n), .d(d), .q(q_all[{index}]), .qn());\n\
             \x20 and (supply0, strong1) #2 g{index}a (d[0], d[1], q_all[{index}][0]);\n\
             \x20 nand #(1, 2) g{index}b (d[2], d[3], q_all[{index}][1]);\n\
             \x20 or  g{index}c (d[4], d[5], q_all[{index}][2]);\n\
             \x20 nor g{index}d (d[6], d[7], q_all[{index}][3]);\n\
             \x20 xor g{index}e (d[0], d[1], q_all[{index}][4]);\n\
             \x20 xnor g{index}f (d[2], d[3], q_all[{index}][5]);\n\
             \x20 buf g{index}g (d[4], d[5], q_all[{index}][6]);\n\
             \x20 not g{index}h (d[6], d[7], q_all[{index}][7]);\n\
             \x20 bufif0 g{index}i (d[0], d[1], q_all[{index}][0]);\n\
             \x20 pullup g{index}j (q_all[{index}][1]);\n"
        );
    }
    out.push_str("  assign q = q_all[0];\nendmodule\n");
    out
}

fn measure<F: FnMut()>(warmup: usize, mut f: F) -> (f64, usize) {
    for _ in 0..warmup {
        f();
    }
    let mut runs = 0;
    let start = Instant::now();
    while start.elapsed().as_millis() < 2_000 {
        f();
        runs += 1;
    }
    (start.elapsed().as_secs_f64() / runs as f64, runs)
}

fn cpu() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("model name"))
                .map(|line| line.split(':').nth(1).unwrap_or("").trim().to_string())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

fn main() {
    let modules = std::env::var("IAPYX_SYNTAX_BENCH_MODULES")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(MODULES);
    let source = netlist(modules);
    let lines = source.lines().count();
    let bytes = source.len();
    let modules = 1 + modules;
    println!("design: synthetic netlist from iapyx-syntax/benches/throughput.rs");
    println!("  {modules} module declarations and instantiations, {lines} lines, {bytes} bytes");
    println!("CPU: {}", cpu());
    println!("threads: 1");
    println!("compiler: {}", rustc_version());
    println!();

    let lex_only = || {
        black_box(iapyx_syntax::lex(black_box(&source)));
    };
    let parse = || {
        let parsed = iapyx_syntax::parse(black_box(&source));
        assert!(parsed.is_ok(), "{}", parsed.render("netlist.v"));
        assert_eq!(parsed.syntax().text().len(), source.len());
        black_box(&parsed);
    };
    let (lex_time, lex_runs) = measure(2, lex_only);
    let (parse_time, parse_runs) = measure(2, parse);
    println!(
        "{:<28} {:>12} {:>12} {:>10} {:>8}",
        "stage", "ms/parse", "Mlines/s", "MB/s", "runs"
    );
    for (name, time, runs) in [
        ("lex", lex_time, lex_runs),
        ("lex + parse + tree", parse_time, parse_runs),
    ] {
        println!(
            "{name:<28} {:>12.2} {:>12.2} {:>10.1} {runs:>8}",
            time * 1e3,
            lines as f64 / time / 1e6,
            bytes as f64 / time / 1e6,
        );
    }
    // A round trip over the tree is one walk of it.
    let parsed = iapyx_syntax::parse(&source);
    let (walk_time, walk_runs) = measure(2, || {
        let mut length = 0usize;
        for token in parsed.syntax().descendant_tokens() {
            length += token.text().len();
        }
        black_box(length);
    });
    println!(
        "{:<28} {:>12.2} {:>12.2} {:>10.1} {walk_runs:>8}",
        "walk tokens of the tree",
        walk_time * 1e3,
        lines as f64 / walk_time / 1e6,
        bytes as f64 / walk_time / 1e6,
    );
}

fn rustc_version() -> String {
    std::process::Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into()))
        .arg("--version")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}
