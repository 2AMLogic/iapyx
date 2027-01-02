//! Elaborates files as one design and prints each diagnostic with its
//! file, line and column, the section of the language an unread construct
//! belongs to, and the macro expansions around it; `--tree` then prints
//! the design: every instance, its objects, what each port bound to a
//! select or to a concatenation binds, its processes, the module paths
//! with their pulse limits, the pulse styles and the timing checks its
//! specify blocks declare, the tasks and functions it declares, and each
//! generate block and named block it holds, under its path, with the
//! objects and the tasks and functions the block declares. The files are
//! read as IEEE 1800; `--verilog` reads them as Verilog-2005.
//!
//! ```sh
//! cargo run -p iapyx --example elaborate -- --tree src/top.sv src/leaf.sv
//! ```

use std::collections::{HashMap, HashSet};
use std::env;
use std::path::PathBuf;
use std::process::exit;
use std::sync::Arc;

use iapyx::design::{
    DefKind, InstanceId, ObjKind, ProcessKind, ScopeId, SourceUnit, SubroutineId, SubroutineKind,
};
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx_preproc::{preprocess_for_elaboration, FsLoader, Options};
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
    let preprocessed = preprocess_for_elaboration(&FsLoader, &files, &Options::default());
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

/// What the listing looks up by instance and by scope, gathered in one
/// pass over the design, each list in the order of declaration.
#[derive(Default)]
struct Index {
    /// The scopes of each instance that [`blocks`] lists.
    blocks: HashMap<InstanceId, Vec<ScopeId>>,
    /// The tasks and functions each scope declares.
    subroutines: HashMap<ScopeId, Vec<SubroutineId>>,
}

impl Index {
    fn new(design: &iapyx::design::Design) -> Self {
        let mut index = Index::default();
        // The scopes of the arguments and locals of the subroutines.
        let mut own = HashSet::new();
        for (number, subroutine) in design.subroutines().iter().enumerate() {
            own.insert(subroutine.own);
            index
                .subroutines
                .entry(subroutine.scope)
                .or_default()
                .push(SubroutineId::from(number as u32));
        }
        for (number, scope) in design.scopes().iter().enumerate() {
            let id = ScopeId::from(number as u32);
            if !scope.name.is_empty() && !own.contains(&id) {
                index.blocks.entry(scope.instance).or_default().push(id);
            }
        }
        index
    }
}
/// The design, an instance at a time.
fn listing(found: &Elaborated) -> String {
    let design = &found.design;
    let index = Index::new(design);
    let mut out = String::new();
    for root in design.roots() {
        instance(design, &index, *root, &mut out);
    }
    out
}

fn instance(design: &iapyx::design::Design, index: &Index, id: InstanceId, out: &mut String) {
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
    objects(design, design.objects_of(id), "  ", out);
    for (port, _) in design.def(found.def).ports.iter().enumerate() {
        if let Some(select) = design.port_select(id, port) {
            let _ = writeln!(out, "  port {port} binds {}", design.expr_text(select));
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
    for path in design.paths_of(id) {
        let _ = writeln!(
            out,
            "  path {} {}{}",
            design
                .position(design.path(path).loc)
                .map_or_else(String::new, |position| position.to_string()),
            design.path_text(path),
            design
                .pulse_limits_text(path)
                .map_or_else(String::new, |limits| format!(" pulse limits {limits}"))
        );
    }
    for style in design.pulse_styles_of(id) {
        let _ = writeln!(
            out,
            "  pulse {} {}",
            design
                .position(design.pulse_style(style).loc)
                .map_or_else(String::new, |position| position.to_string()),
            design.pulse_style_text(style)
        );
    }
    for check in design.timing_checks_of(id) {
        let _ = writeln!(
            out,
            "  check {} {}",
            design
                .position(design.timing_check(check).loc)
                .map_or_else(String::new, |position| position.to_string()),
            design.timing_check_text(check)
        );
    }
    if let Some(scope) = found.scope {
        subroutines(design, index, scope, "  ", out);
        blocks(design, index, id, scope, out);
    }
    for child in design.children(id) {
        instance(design, index, *child, out);
    }
}

/// The objects a scope declares.
fn objects(
    design: &iapyx::design::Design,
    declared: &[iapyx::design::ObjectId],
    indent: &str,
    out: &mut String,
) {
    use std::fmt::Write;
    for id in declared {
        let object = design.object(*id);
        let _ = writeln!(
            out,
            "{indent}{} {} {} {}{}",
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
}

/// The tasks and functions a scope declares, each with the return variable
/// of a function and the locals of its body.
fn subroutines(
    design: &iapyx::design::Design,
    index: &Index,
    scope: ScopeId,
    indent: &str,
    out: &mut String,
) {
    use std::fmt::Write;
    for id in index.subroutines.get(&scope).into_iter().flatten() {
        let subroutine = design.subroutine(*id);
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
            "{indent}{}{} {}({}) {}",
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
        for object in design.scope(subroutine.own).objects.iter() {
            let id = *object;
            let initializer = subroutine
                .initializers
                .iter()
                .find(|initializer| initializer.object == id)
                .map_or_else(String::new, |initializer| {
                    format!(" = {}", design.expr_text(initializer.value))
                });
            let object = design.object(id);
            // An argument is on the line of the subroutine. The initializer
            // of its variable declaration is no default, so it is its own.
            if subroutine
                .arguments
                .iter()
                .any(|argument| argument.object == id)
            {
                if !initializer.is_empty() {
                    let _ = writeln!(out, "{indent}  {} declared{initializer}", object.name);
                }
                continue;
            }
            let _ = writeln!(
                out,
                "{indent}  {} {} {}{}",
                object.name,
                kind(object),
                design.r#type(object.ty),
                initializer
            );
        }
    }
}

/// The scopes an instance holds besides its own: each generate block and
/// each named block, under its path, with the objects and the tasks and
/// functions it declares. A scope without a name is no segment of a path
/// and is not listed, and the scope of a subroutine's arguments and locals
/// is listed under the subroutine.
fn blocks(
    design: &iapyx::design::Design,
    index: &Index,
    owner: InstanceId,
    own: ScopeId,
    out: &mut String,
) {
    use std::fmt::Write;
    for id in index.blocks.get(&owner).into_iter().flatten().copied() {
        if id == own {
            continue;
        }
        let scope = design.scope(id);
        let _ = writeln!(
            out,
            "  scope {} ({})",
            design.scope_path(id),
            design
                .position(scope.loc)
                .map_or_else(String::new, |position| position.to_string())
        );
        objects(design, &scope.objects, "    ", out);
        subroutines(design, index, id, "    ", out);
    }
}

/// What an object is.
fn kind(object: &iapyx::design::Object) -> String {
    let mut kind = match &object.kind {
        ObjKind::Net(net) => net.to_string(),
        ObjKind::Var => "var".to_owned(),
        ObjKind::Param { local, .. } => if *local { "localparam" } else { "parameter" }.to_owned(),
        ObjKind::Specparam { .. } => "specparam".to_owned(),
        ObjKind::Event => "event".to_owned(),
    };
    if object.automatic {
        kind.push_str(" (automatic)");
    }
    if object.implicit {
        kind.push_str(" (implicit)");
    }
    kind
}
