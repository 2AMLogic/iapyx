//! Parses files as IEEE 1800 SystemVerilog and prints each diagnostic with
//! its file, line and column; a file that parses prints `ok`. `--tree`
//! prints the tree after the diagnostics, `--verilog` reads the files as
//! Verilog-2005 instead.
//!
//! ```sh
//! cargo run -p iapyx-syntax --example sv -- src/top.sv
//! ```

use iapyx_syntax::{dump, Language};
use std::env;
use std::fs;

fn main() {
    let mut tree = false;
    let mut language = Language::SystemVerilog;
    let mut paths = Vec::new();
    for argument in env::args().skip(1) {
        match argument.as_str() {
            "--tree" => tree = true,
            "--verilog" => language = Language::Verilog2005,
            _ => paths.push(argument),
        }
    }
    if paths.is_empty() {
        eprintln!("usage: sv [--tree] [--verilog] FILE...");
        std::process::exit(2);
    }
    for path in &paths {
        let source = match fs::read_to_string(path) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("sv: {path}: {error}");
                std::process::exit(2);
            }
        };
        let parsed = language.parse(&source);
        if parsed.is_ok() {
            println!("ok   {path}");
        } else {
            println!("{}", parsed.render(path));
        }
        if tree {
            println!("{}", dump(&parsed.syntax()));
        }
    }
}
