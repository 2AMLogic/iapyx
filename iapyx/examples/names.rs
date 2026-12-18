//! Resolves the names of files read as IEEE 1800 SystemVerilog and prints
//! each name that does not resolve with its file, line and column; a
//! compilation whose names all resolve prints `ok`. `--tree` prints the
//! scopes and the instances under `$root` after the diagnostics,
//! `--verilog` reads the files as Verilog-2005 instead.
//!
//! ```sh
//! cargo run -p iapyx --example names -- src/top.sv
//! ```

use iapyx::names::{Design, SourceFile, SymbolKind, Target};
use iapyx_syntax::Language;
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
        eprintln!("usage: names [--tree] [--verilog] FILE...");
        std::process::exit(2);
    }
    let mut files = Vec::new();
    for path in &paths {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("names: {path}: {error}");
                std::process::exit(2);
            }
        };
        files.push(SourceFile::new(path.clone(), text, language));
    }
    let design = Design::resolve(files);
    if design.has_errors() {
        print!("{}", design.render());
    } else {
        println!("ok   {}", paths.join(" "));
    }
    if tree {
        print!("{}", outline(&design));
    }
}

/// The scopes with their symbols, then the instances under `$root`.
fn outline(design: &Design) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for (id, scope) in design.scopes().iter().enumerate() {
        let _ = writeln!(
            out,
            "scope {id}: {} {} (parent {:?}, element {:?})",
            scope.kind.as_str(),
            scope.name.as_deref().unwrap_or("-"),
            scope.parent,
            scope.element
        );
        for (name, &symbol) in &scope.symbols {
            let symbol = design.symbol(symbol);
            let _ = writeln!(
                out,
                "  {name}: {}",
                match symbol.kind {
                    SymbolKind::Element(element) => {
                        format!(
                            "{} `{}`",
                            design.element_by_id(element).kind.as_str(),
                            design.element_by_id(element).name
                        )
                    }
                    SymbolKind::Instance {
                        target: Some(element),
                        ..
                    } => {
                        format!("instance of `{}`", design.element_by_id(element).name)
                    }
                    ref other => other.as_str().to_owned(),
                }
            );
        }
    }
    for reference in design.references() {
        let target = match reference.target {
            Some(Target::Symbol(symbol)) => {
                format!("symbol {symbol} ({})", design.symbol(symbol).name)
            }
            Some(Target::Member(symbol)) => {
                format!("member {symbol} ({})", design.symbol(symbol).name)
            }
            Some(Target::Scope(scope)) => format!("scope {scope}"),
            Some(Target::Instance(instance)) => {
                format!("instance {instance} ({})", design.instance(instance).name)
            }
            Some(Target::Builtin) => "a built-in".to_owned(),
            None => "unresolved".to_owned(),
        };
        let _ = writeln!(out, "{} -> {target}", reference.node.text());
    }
    for (id, instance) in design.instances().iter().enumerate() {
        let _ = writeln!(
            out,
            "instance {id}: {} -> {:?} (parent {:?}, array {})",
            instance.name,
            instance
                .element
                .map(|element| design.element_by_id(element).name.clone()),
            instance.parent,
            instance.array
        );
    }
    out
}
