//! Elaborates files as one design and prints each diagnostic with its
//! file, line and column, the section of the language an unread construct
//! belongs to, and the macro expansions around it; `--tree` then prints
//! the design: every instance, its objects, what each port bound to a
//! select or to a concatenation binds, its processes and the tasks and
//! functions it declares. The files are
//! read as IEEE 1800; `--verilog` reads them as Verilog-2005.
//!
//! ```sh
//! cargo run -p iapyx --example elaborate -- --tree src/top.sv src/leaf.sv
//! ```

use std::env;
use std::path::PathBuf;
use std::process::exit;
use std::sync::Arc;

use iapyx::design::{DefKind, ObjKind, ProcessKind, SourceUnit, SubroutineKind};
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx_syntax::Language;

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
        eprintln!("usage: elaborate [--tree] [--verilog] FILE...");
        exit(2);
    }
    let files: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let preprocessed = iapyx_preproc::preprocess(&files, &iapyx_preproc::Options::default());
    let mut status = i32::from(preprocessed.has_errors());
    for diagnostic in &preprocessed.diagnostics {
        println!("{diagnostic}");
    }
    let unit = SourceUnit::preprocessed(
        Arc::from(preprocessed.text.as_str()),
        Arc::new(preprocessed.map),
    );
    let found = elaborate(
        vec![SourceFile::with_source(
            language.parse(&preprocessed.text),
            unit,
        )],
        None,
    );
    status |= i32::from(found.has_errors());
    for diagnostic in &found.diagnostics {
        let mut text = diagnostic.render(&found.design.sources);
        if diagnostic.message.ends_with("yet") {
            // The section an unread construct belongs to, for the
            // coverage table.
            let section = diagnostic
                .section
                .map_or_else(String::new, |section| format!(" [{}]", section.id()));
            let end = text.trim_end().len();
            text.insert_str(end, &section);
        }
        print!("{text}");
    }
    if tree {
        print!("{}", listing(&found));
    }
    exit(status.min(1));
}

/// The design, an instance at a time.
fn listing(found: &Elaborated) -> String {
    let design = &found.design;
    let mut out = String::new();
    for root in design.roots() {
        instance(design, *root, &mut out);
    }
    out
}

fn instance(design: &iapyx::design::Design, id: iapyx::design::InstanceId, out: &mut String) {
    use std::fmt::Write;
    let found = design.instance(id);
    let _ = writeln!(
        out,
        "{}: {} ({})",
        design.instance_path(id),
        match design.def(found.def).kind {
            DefKind::Gate(kind) => kind.name().to_owned(),
            _ => design.def(found.def).name.clone(),
        },
        design
            .position(found.loc)
            .map_or_else(String::new, |position| position.to_string())
    );
    for object in design.objects_of(id) {
        let object = design.object(*object);
        let _ = writeln!(
            out,
            "  {} {} {} {}{}",
            design
                .position(object.loc)
                .map_or_else(String::new, |position| position.to_string()),
            object.name,
            kind(object),
            design.r#type(object.ty),
            object
                .port
                .map_or_else(String::new, |direction| format!(" {direction}"))
        );
    }
    for (index, _) in design.def(found.def).ports.iter().enumerate() {
        if let Some(select) = design.port_select(id, index) {
            let _ = writeln!(out, "  port {index} binds {}", design.expr_text(select));
        }
    }
    for process in design.processes_of(id) {
        let process = design.process(process);
        let what = match &process.kind {
            ProcessKind::Procedural { construct, body } => {
                format!("{construct:?} {}", design.stmt_text(*body))
            }
            ProcessKind::Continuous { assigns, .. } => assigns
                .iter()
                .map(|assign| {
                    format!(
                        "{} = {}",
                        design.expr_text(assign.lhs),
                        design.expr_text(assign.rhs)
                    )
                })
                .collect::<Vec<_>>()
                .join(", "),
            ProcessKind::Gate { instance, .. } => {
                let gate = design.instance(*instance);
                format!(
                    "{} ({})",
                    design.def(gate.def).name,
                    gate.connections
                        .iter()
                        .filter_map(|connection| connection.expr.map(|expr| design.expr_text(expr)))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        };
        let _ = writeln!(
            out,
            "  process {} {}",
            design
                .position(process.loc)
                .map_or_else(String::new, |position| position.to_string()),
            what
        );
    }
    if let Some(scope) = found.scope {
        for subroutine in design.subroutines_of(scope) {
            let subroutine = design.subroutine(subroutine);
            let arguments = subroutine
                .arguments
                .iter()
                .map(|argument| {
                    let default = argument.default.map_or_else(String::new, |default| {
                        format!(" = {}", design.expr_text(default))
                    });
                    format!(
                        "{} {} {}{}",
                        argument.direction,
                        design.r#type(design.object(argument.object).ty),
                        argument.name,
                        default
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                out,
                "  {}{} {}({}) {}",
                match subroutine.kind {
                    SubroutineKind::Task => "task".to_owned(),
                    SubroutineKind::Function { returns: None } => "void function".to_owned(),
                    SubroutineKind::Function { .. } => "function".to_owned(),
                },
                if subroutine.automatic {
                    " automatic"
                } else {
                    ""
                },
                subroutine.name,
                arguments,
                subroutine.body.map_or_else(
                    || "is never called".to_owned(),
                    |body| design.stmt_text(body)
                )
            );
            // The return variable of a function and the locals of the body.
            for object in design.scope(subroutine.own).objects.iter() {
                if subroutine
                    .arguments
                    .iter()
                    .any(|argument| argument.object == *object)
                {
                    continue;
                }
                let object = design.object(*object);
                let _ = writeln!(
                    out,
                    "    {} {} {}",
                    object.name,
                    kind(object),
                    design.r#type(object.ty)
                );
            }
        }
    }
    for child in design.children(id) {
        instance(design, *child, out);
    }
}

/// What an object is.
fn kind(object: &iapyx::design::Object) -> String {
    let kind = match &object.kind {
        ObjKind::Net(net) => net.to_string(),
        ObjKind::Var => "var".to_owned(),
        ObjKind::Param { local, .. } => if *local { "localparam" } else { "parameter" }.to_owned(),
        ObjKind::Specparam { .. } => "specparam".to_owned(),
        ObjKind::Event => "event".to_owned(),
    };
    if object.implicit {
        format!("{kind} (implicit)")
    } else {
        kind
    }
}
