//! A call through a hierarchy names the task or the function of the
//! instance its path leads to, and a `disable` through a hierarchy ends the
//! named block or the task of it (IEEE 1364-2005 §10.2.2, §12.5; IEEE
//! 1800-2017 §9.6.2, §13.5, §23.6; A.6.5, A.9.3). A `disable` by the name
//! of a task or of a named block that does not enclose the statement is
//! bound the same way (IEEE 1800-2017 §9.6, §9.6.2, §23.7.1). The tests pin
//! what the pinned references run and refuse beside what elaboration holds,
//! and the disagreements they record are rows of
//! `docs/elaboration-coverage/disagreements/178-*.md`.

use super::*;

/// A task and a function called through a hierarchy, and a block and a task
/// disabled through one, in a program both references run in either
/// language: the task `t` and the function `f` of `leaf` are called in the
/// instance `u`, the block `b` and the task `tk` of `u` are disabled, and
/// what the calls return and what the disables stop is printed.
const HIERARCHICAL_CALLS: &str = concat!(
    "module leaf;\n",
    "  integer c = 0;\n",
    "  initial begin : b\n",
    "    forever begin #5; c = c + 1; end\n",
    "  end\n",
    "  task tk;\n",
    "    begin : inner\n",
    "      forever begin #3; c = c + 100; end\n",
    "    end\n",
    "  endtask\n",
    "  function integer f;\n",
    "    input a;\n",
    "    integer a;\n",
    "    begin f = a * 2; end\n",
    "  endfunction\n",
    "  task t;\n",
    "    input a;\n",
    "    output y;\n",
    "    integer a, y;\n",
    "    begin y = a + 1; end\n",
    "  endtask\n",
    "endmodule\n",
    "module top;\n",
    "  integer r, q;\n",
    "  leaf u();\n",
    "  initial u.tk;\n",
    "  initial begin\n",
    "    u.t(3, r);\n",
    "    #12 disable u.b;\n",
    "    #10 disable u.tk;\n",
    "    q = u.f(21);\n",
    "    #10 $display(\"r=%0d q=%0d c=%0d\", r, q, u.c);\n",
    "    $finish(0);\n",
    "  end\n",
    "endmodule\n",
);

/// The same with the forms of IEEE 1800: an element of an instance array,
/// named actuals, a function declared `void`, and a call and a `disable`
/// from `$root`. Icarus Verilog 13.0 has no `$root`.
const HIERARCHICAL_CALLS_SV: &str = concat!(
    "module leaf;\n",
    "  integer c = 0, n = 0;\n",
    "  initial begin : b\n",
    "    forever begin #5; c = c + 1; end\n",
    "  end\n",
    "  task tk; begin : inner forever begin #3; c = c + 100; end end endtask\n",
    "  function automatic integer f(input integer a); f = a * 2; endfunction\n",
    "  function void v(); n = n + 1; endfunction\n",
    "  task t(input integer a, output integer y); y = a + 1; endtask\n",
    "endmodule\n",
    "module top;\n",
    "  integer r, q;\n",
    "  leaf u(), a[1:0]();\n",
    "  initial u.tk;\n",
    "  initial begin\n",
    "    u.t(3, r);\n",
    "    a[1].t(.y(q), .a(20));\n",
    "    u.v();\n",
    "    $root.top.u.v();\n",
    "    #12 disable u.b;\n",
    "    #10 disable u.tk;\n",
    "    disable $root.top.u.tk;\n",
    "    q = q + u.f(1);\n",
    "    #10 $display(\"r=%0d q=%0d c=%0d n=%0d\", r, q, u.c, u.n);\n",
    "    $finish(0);\n",
    "  end\n",
    "endmodule\n",
);

/// The statements of each procedural process of an instance, in source
/// order, each before the statements it holds.
fn statements_of(found: &Elaborated, path: &str) -> Vec<iapyx::design::StmtId> {
    let design = &found.design;
    let instance = match design.find(path) {
        Some(Found::Instance(instance)) => instance,
        other => panic!("`{path}` is {other:?}, not an instance"),
    };
    let mut stack: Vec<_> = design
        .processes_of(instance)
        .filter_map(|process| match &design.process(process).kind {
            ProcessKind::Procedural { body, .. } => Some(*body),
            _ => None,
        })
        .collect();
    stack.reverse();
    let mut statements = Vec::new();
    while let Some(statement) = stack.pop() {
        statements.push(statement);
        let mut children = design.stmt(statement).children();
        children.reverse();
        stack.extend(children);
    }
    statements
}

/// The calls of a task or a function among the statements, in source order:
/// the call as the design writes it, the path of the subroutine it names,
/// and the text of each actual.
fn calls_through(found: &Elaborated, path: &str) -> Vec<(String, String, Vec<String>)> {
    let design = &found.design;
    let mut calls = Vec::new();
    for statement in statements_of(found, path) {
        for expr in design.stmt(statement).exprs() {
            let mut stack = vec![expr];
            while let Some(id) = stack.pop() {
                match &design.expr(id).kind {
                    ExprKind::Call {
                        callee: Callee::Function(callee),
                        args,
                    } => calls.push((
                        design.expr_text(id),
                        design.scope_path(design.subroutine(*callee).own),
                        args.iter().map(|arg| design.expr_text(*arg)).collect(),
                    )),
                    _ => stack.extend(design.expr(id).operands().into_iter().rev()),
                }
            }
        }
    }
    calls
}

/// Where the target of each `disable` among the statements is: the path of
/// the task whose body it is, or the instance of the process that holds the
/// block, and the block as the design writes it.
fn disables_through(found: &Elaborated, path: &str) -> Vec<(String, String)> {
    let design = &found.design;
    statements_of(found, path)
        .into_iter()
        .filter_map(|statement| match &design.stmt(statement).kind {
            StmtKind::Disable { name, target } => Some((name.clone(), *target)),
            _ => None,
        })
        .map(|(name, target)| {
            let target = target.expect("a `disable` the design reads has its target");
            let task = design
                .subroutines()
                .iter()
                .find(|subroutine| subroutine.body == Some(target));
            let where_ = match task {
                Some(task) => design.scope_path(task.own),
                None => {
                    let holder = (0..design.processes().len() as u32)
                        .map(iapyx::design::ProcessId::from)
                        .find(|process| {
                            let ProcessKind::Procedural { body, .. } =
                                design.process(*process).kind
                            else {
                                return false;
                            };
                            let mut stack = vec![body];
                            while let Some(id) = stack.pop() {
                                if id == target {
                                    return true;
                                }
                                stack.extend(design.stmt(id).children());
                            }
                            false
                        })
                        .map(|process| design.instance_path(design.process(process).instance))
                        .unwrap_or_else(|| {
                            panic!("`disable {name};` names a statement in no process")
                        });
                    format!("{holder} {}", design.stmt_text(target))
                }
            };
            (name, where_)
        })
        .collect()
}

/// The tasks and functions an instance declares, by path, and whether the
/// design holds the body of each.
fn held_bodies(found: &Elaborated, path: &str) -> Vec<(String, bool)> {
    let design = &found.design;
    let Some(Found::Instance(instance)) = design.find(path) else {
        panic!("`{path}` is no instance")
    };
    design
        .subroutines()
        .iter()
        .filter(|subroutine| subroutine.instance == instance)
        .map(|subroutine| (design.scope_path(subroutine.own), subroutine.body.is_some()))
        .collect()
}

/// A call through a hierarchy names the task or the function of the
/// instance its path leads to and a `disable` through one ends the block or
/// the task of it (IEEE 1364-2005 §10.2.2, §12.5; IEEE 1800-2017 §9.6.2,
/// §13.5, §23.6): Icarus Verilog 13.0 and Verilator 5.054 run the program
/// alike in Verilog-2005 and in SystemVerilog, the calls giving what the
/// callees return and the disables stopping what they name, and elaboration
/// holds each call with its callee in that instance and each `disable` with
/// its target in it.
#[test]
fn calls_and_disables_through_a_hierarchy_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-calls");
    let loop_ = "forever begin #5; c = c + 1; end";
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let parsed = language.parse(HIERARCHICAL_CALLS);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{}", found.render());
        assert_eq!(
            calls_through(&found, "top"),
            [
                ("u.tk()".to_owned(), "top.u.tk".to_owned(), vec![]),
                (
                    "u.t(3, r)".to_owned(),
                    "top.u.t".to_owned(),
                    vec!["3".to_owned(), "r".to_owned()]
                ),
                (
                    "u.f(21)".to_owned(),
                    "top.u.f".to_owned(),
                    vec!["21".to_owned()]
                ),
            ],
            "{language:?}"
        );
        assert_eq!(
            disables_through(&found, "top"),
            [
                ("u.b".to_owned(), format!("top.u begin : b {loop_} end")),
                ("u.tk".to_owned(), "top.u.tk".to_owned()),
            ],
            "{language:?}"
        );
        assert_eq!(
            held_bodies(&found, "top.u"),
            [
                ("top.u.tk".to_owned(), true),
                ("top.u.f".to_owned(), true),
                ("top.u.t".to_owned(), true),
            ]
        );
        let source = work.path().join(format!("top{index}.v"));
        fs::write(&source, HIERARCHICAL_CALLS).expect("the source");
        for (simulator, _, version) in &references {
            let (icarus, verilator) = match language {
                Language::Verilog2005 => ("-g2005", "1364-2005"),
                Language::SystemVerilog => ("-g2012", "1800-2017"),
            };
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, &source, work.path(), index)
            } else {
                run_verilator_as(Some(verilator), &source, work.path(), index)
            };
            let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&ran), ["r=4 q=42 c=702"], "{simulator} {version}");
        }
    }

    // The forms of IEEE 1800, which Verilator 5.054 reads; Icarus Verilog
    // 13.0 has no `$root` and refuses the program.
    let parsed = Language::SystemVerilog.parse(HIERARCHICAL_CALLS_SV);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(
        calls_through(&found, "top"),
        [
            ("u.tk()".to_owned(), "top.u.tk".to_owned(), vec![]),
            (
                "u.t(3, r)".to_owned(),
                "top.u.t".to_owned(),
                vec!["3".to_owned(), "r".to_owned()]
            ),
            (
                "a[1].t(20, q)".to_owned(),
                "top.a[1].t".to_owned(),
                vec!["20".to_owned(), "q".to_owned()]
            ),
            ("u.v()".to_owned(), "top.u.v".to_owned(), vec![]),
            ("$root.top.u.v()".to_owned(), "top.u.v".to_owned(), vec![]),
            (
                "u.f(1)".to_owned(),
                "top.u.f".to_owned(),
                vec!["1".to_owned()]
            ),
        ]
    );
    assert_eq!(
        disables_through(&found, "top"),
        [
            (
                "u.b".to_owned(),
                "top.u begin : b forever begin #5; c = c + 1; end end".to_owned()
            ),
            ("u.tk".to_owned(), "top.u.tk".to_owned()),
            ("$root.top.u.tk".to_owned(), "top.u.tk".to_owned()),
        ]
    );
    assert_eq!(
        held_bodies(&found, "top.a[1]"),
        [
            ("top.a[1].tk".to_owned(), false),
            ("top.a[1].f".to_owned(), false),
            ("top.a[1].v".to_owned(), false),
            ("top.a[1].t".to_owned(), true),
        ]
    );
    let source = work.path().join("top2.sv");
    fs::write(&source, HIERARCHICAL_CALLS_SV).expect("the source");
    if let Some((_, _, version)) = references
        .iter()
        .find(|(simulator, _, _)| *simulator == "verilator")
    {
        let ran = run_verilator_as(Some("1800-2017"), &source, work.path(), 2)
            .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
        assert_eq!(lines(&ran), ["r=4 q=23 c=702 n=2"], "verilator {version}");
    }
    if let Some((simulator, _, version)) = references
        .iter()
        .find(|(simulator, _, _)| *simulator == "iverilog")
    {
        let refused = run_iverilog_as("-g2012", &source, work.path(), 3)
            .expect_err("Icarus Verilog 13.0 has no `$root`");
        assert!(
            refused.contains("syntax error"),
            "{simulator} {version}: {refused}"
        );
    }
}

/// What a call or a `disable` through a hierarchy names and cannot be
/// used as: both references refuse each, and elaboration reports it at the
/// statement (IEEE 1364-2005 §10.2.2, §12.5; IEEE 1800-2017 §9.6.2,
/// §13.5, A.6.5, A.9.3).
#[test]
fn calls_and_disables_through_a_hierarchy_are_refused_as_the_references_refuse_them() {
    const LEAF: &str = concat!(
        "module leaf; integer x = 0;\n",
        "  function integer f; input a; integer a; begin f = a * 2; end endfunction\n",
        "  task t; input a; output y; integer a, y; begin y = a + 1; end endtask\n",
        "  initial begin : b forever begin #5; end end\n",
        "endmodule\n",
    );
    let rows: [(&str, &str, &str, &str); 8] = [
        (
            "r = u.t(2, r);",
            "`u.t` is a task and cannot be called in an expression",
            "No function named `u.t' found",
            "Cannot call a task/void-function as a function: 't'",
        ),
        (
            "r = u.x(1);",
            "`u.x` names a variable and cannot be called",
            "Object x in top.u is not a function",
            "Found definition of 'u.x' as a VAR but expected a task/function",
        ),
        (
            "u.b();",
            "`u.b` names a block and cannot be called",
            "Enable of unknown task ``u.b''",
            "Found definition of 'u.b' as a BEGIN but expected a task/function",
        ),
        (
            "disable u.f;",
            "`u.f` names a function and cannot be disabled",
            "Cannot disable functions",
            "Node of type FUNCREF 'f' referenced by disable",
        ),
        (
            "disable u.x;",
            "`u.x` does not name a block or a task for `disable`",
            "Cannot find scope u.x in top",
            "Found definition of 'u.x' as a VAR but expected a block/task",
        ),
        (
            "disable u.nope;",
            "the module `leaf` declares no `nope`",
            "Cannot find scope u.nope in top",
            "Can't find definition of 'nope' in dotted block/task: 'u.nope'",
        ),
        (
            "u.t(1);",
            "the argument `y` of the task `u.t` is not given by the call",
            "Missing argument 2 of call to task",
            "Missing argument on non-defaulted argument 'y' in function call to TASK 't'",
        ),
        (
            "u.t(1, 2);",
            "the actual of an output argument `y` of the task `u.t` shall be an lvalue",
            "Constant values not allowed in l-value expressions",
            "Function/task output connected to constant instead of variable: 'y'",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-calls-refused");
    let mut failures = Vec::new();
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        for (item, report, icarus, verilator) in rows {
            let program = format!(
                "{LEAF}module top; integer r; leaf u();\n  initial begin {item} end\nendmodule\n"
            );
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{item}: {}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            let rendered = found.render();
            if !rendered.contains(report) {
                failures.push(format!(
                    "iapyx, read as {language:?}, reads `{item}`: {rendered}"
                ));
            }
            if found.unsupported().next().is_some() {
                failures.push(format!(
                    "iapyx, read as {language:?}, reports `{item}` as not elaborated: {rendered}"
                ));
            }
            let path = work.path().join(format!("case{index}.v"));
            fs::write(&path, &program).expect("the source");
            for (simulator, _, version) in &references {
                let wanted = if *simulator == "iverilog" {
                    icarus
                } else {
                    verilator
                };
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("case{index}.vvp")),
                );
                if accepted || !printed.contains(wanted) {
                    failures.push(format!(
                        "{simulator} {version}, read as {language:?}, reads `{item}` otherwise \
                         than recorded: {printed}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The `disable` statements through a hierarchy the references read apart,
/// and what elaboration does with each, pinned. A block inside a task is
/// disabled as Icarus Verilog 13.0 reads it; Verilator 5.054 refuses it. The
/// disagreements are recorded in `docs/elaboration-coverage.md`.
#[test]
fn disables_through_a_hierarchy_the_references_read_apart_are_recorded() {
    const LEAF: &str = concat!(
        "module leaf; integer c = 0;\n",
        "  initial begin : b forever begin #5; c = c + 1; end end\n",
        "  task tk; integer k; begin : inner forever begin #3; end end endtask\n",
        "endmodule\n",
    );
    type Read = Result<(), &'static str>;
    // The statement of the process of `top`, what elaboration reports, and
    // what each reference does.
    let rows: [(&str, Option<&str>, Read, Read); 2] = [
        (
            "disable u.tk.inner;",
            Some("a disable through what is not elaborated"),
            Ok(()),
            Err("Node of type MEMBERSEL 'inner' referenced by disable"),
        ),
        (
            "u.tk(); disable u.tk.inner;",
            None,
            Ok(()),
            Err("Node of type MEMBERSEL 'inner' referenced by disable"),
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-disables-apart");
    let mut failures = Vec::new();
    let check =
        |found: &Elaborated, item: &str, report: Option<&str>, failures: &mut Vec<String>| {
            let rendered = found.render();
            match report {
                Some(report) if !rendered.contains(report) => {
                    failures.push(format!("iapyx reads `{item}`: {rendered}"))
                }
                None if !rendered.is_empty() => {
                    failures.push(format!("iapyx reads `{item}`: {rendered}"))
                }
                _ => {}
            }
            if report.is_none() {
                // The block inside the task is the target, in the instance.
                let [(_, where_)] = &disables_through(found, "top")[..] else {
                    failures.push(format!(
                        "iapyx holds one `disable` for `{item}`: {rendered}"
                    ));
                    return;
                };
                if !where_.starts_with("top.u.tk") {
                    failures.push(format!("iapyx holds `disable u.tk.inner;` at `{where_}`"));
                }
            }
        };
    for (index, (item, report, icarus, verilator)) in rows.iter().enumerate() {
        let program =
            format!("{LEAF}module top; leaf u();\n  initial begin {item} end\nendmodule\n");
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{item}: {}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        check(&found, item, *report, &mut failures);
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &program).expect("the source");
        for (simulator, _, version) in &references {
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(
                simulator,
                &flags,
                &path,
                &work.path().join(format!("case{index}.vvp")),
            );
            let as_recorded = match expected {
                Ok(()) => accepted,
                Err(message) => !accepted && printed.contains(message),
            };
            if !as_recorded {
                failures.push(format!(
                    "{simulator} {version} reads `{item}` otherwise than recorded: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A call through a hierarchy in a body only such a call reaches, and one
/// in the body that call reaches in turn: elaboration binds each, and the
/// references run them, as IEEE 1800 and as Verilog-2005 (IEEE 1364-2005
/// §12.5; IEEE 1800-2017 §23.6, §23.8).
#[test]
fn calls_through_a_hierarchy_nested_in_bodies_run_as_the_references_run_them() {
    const NESTED: &str = concat!(
        "module deep; integer z = 0;\n",
        "  task dz; begin : dzi z = z + 7; end endtask\n",
        "endmodule\n",
        "module mid;\n",
        "  task dm; begin top.p.dz; end endtask\n",
        "endmodule\n",
        "module leaf;\n",
        "  task tk; begin : inner top.m.dm; end endtask\n",
        "endmodule\n",
        "module top;\n",
        "  leaf u(); mid m(); deep p();\n",
        "  initial begin u.tk; #1 $display(\"z=%0d\", top.p.z); $finish(0); end\n",
        "endmodule\n",
    );
    nested_calls_run_as_the_references_run_them(
        "hierarchical-calls-nested",
        NESTED,
        &["top.u", "top.m", "top.p"],
    );
}

/// A call by name in a body only a call through a hierarchy reaches, and
/// one in the body that call reaches in turn: elaboration lowers each body,
/// and the references run them, as IEEE 1800 and as Verilog-2005
/// (IEEE 1364-2005 §10.2.2, §12.5; IEEE 1800-2017 §13.3, §23.6).
#[test]
fn calls_by_name_in_bodies_calls_through_a_hierarchy_reach_run_as_the_references_run_them() {
    const BY_NAME: &str = concat!(
        "module leaf; integer z = 0;\n",
        "  task b3; begin : b3i z = z + 7; end endtask\n",
        "  task b2; begin b3; end endtask\n",
        "  task tk; begin b2; end endtask\n",
        "endmodule\n",
        "module top;\n",
        "  leaf u();\n",
        "  initial begin u.tk; #1 $display(\"z=%0d\", top.u.z); $finish(0); end\n",
        "endmodule\n",
    );
    nested_calls_run_as_the_references_run_them("hierarchical-calls-by-name", BY_NAME, &["top.u"]);
}

/// Elaborates `program` as both languages, holding every task body of
/// `instances`, and runs it in the references, which print `z=7`.
fn nested_calls_run_as_the_references_run_them(name: &str, program: &str, instances: &[&str]) {
    let references = references();
    let work = Scratch::new("iapyx-elab", name);
    let source = work.path().join("nested.v");
    fs::write(&source, program).expect("the source");
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let parsed = language.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("nested.v"));
        let found = elaborate(vec![SourceFile::new("nested.v", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{}", found.render());
        for &path in instances {
            assert!(
                held_bodies(&found, path).iter().all(|(_, held)| *held),
                "{language:?}: {path}"
            );
        }
        for (simulator, _, version) in &references {
            let (icarus, verilator) = match language {
                Language::Verilog2005 => ("-g2005", "1364-2005"),
                Language::SystemVerilog => ("-g2012", "1800-2017"),
            };
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, &source, work.path(), index)
            } else {
                run_verilator_as(Some(verilator), &source, work.path(), index)
            };
            let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&ran), ["z=7"], "{simulator} {version}");
        }
    }
}

/// Each `disable` the design holds, in the order it was lowered: its name
/// and, where it has a target, the path of the task whose body it is. A
/// target that is a block is the path of the block.
fn disables_held(found: &Elaborated) -> Vec<(String, Option<String>)> {
    let design = &found.design;
    (0..design.stmts().len() as u32)
        .map(iapyx::design::StmtId::from)
        .filter_map(|id| match &design.stmt(id).kind {
            StmtKind::Disable { name, target } => Some((name.clone(), *target)),
            _ => None,
        })
        .map(|(name, target)| {
            let target = target.map(|target| {
                design
                    .subroutines()
                    .iter()
                    .find(|subroutine| subroutine.body == Some(target))
                    .map_or_else(
                        || design.stmt_text(target),
                        |task| design.scope_path(task.own),
                    )
            });
            (name, target)
        })
        .collect()
}

/// A `disable` names a task by its name as it names one through a
/// hierarchy (IEEE 1364-2005 clause 11; IEEE 1800-2017 §9.6.2): the task
/// `tk` is ended by its name from another process, the task `rk` returns
/// by disabling itself from inside, and a task no call reaches, `nk` of
/// `top` and of `u`, is disabled by its name and through a hierarchy,
/// which ends nothing. Icarus Verilog 13.0 and Verilator 5.054 run the
/// program alike in Verilog-2005 and in SystemVerilog, and elaboration
/// holds each `disable` with the body of its task as its target, and with
/// none where no call reaches the task.
#[test]
fn disables_of_a_task_by_name_run_as_the_references_run_them() {
    const BY_NAME: &str = concat!(
        "module leaf;\n",
        "  integer c = 0;\n",
        "  task nk; begin : inner forever begin #3; c = c + 1000; end end endtask\n",
        "endmodule\n",
        "module top;\n",
        "  integer c = 0, d = 0;\n",
        "  leaf u();\n",
        "  task tk;\n",
        "    begin : inner\n",
        "      forever begin #3; c = c + 100; end\n",
        "    end\n",
        "  endtask\n",
        "  task rk;\n",
        "    integer n;\n",
        "    begin\n",
        "      for (n = 0; n < 10; n = n + 1) begin\n",
        "        #2 d = d + 1;\n",
        "        if (d == 3) disable rk;\n",
        "      end\n",
        "      d = d + 1000;\n",
        "    end\n",
        "  endtask\n",
        "  task nk;\n",
        "    begin : inner forever begin #3; c = c + 1000; end end\n",
        "  endtask\n",
        "  initial tk;\n",
        "  initial rk;\n",
        "  initial begin\n",
        "    #12 disable tk;\n",
        "    disable nk;\n",
        "    disable u.nk;\n",
        "    #10 $display(\"c=%0d d=%0d u.c=%0d\", c, d, u.c);\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-by-name");
    let source = work.path().join("top.v");
    fs::write(&source, BY_NAME).expect("the source");
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let parsed = language.parse(BY_NAME);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{language:?}: {}",
            found.render()
        );
        assert!(
            found.design.is_complete(),
            "{language:?}: {}",
            found.render()
        );
        assert_eq!(
            disables_held(&found),
            [
                ("tk".to_owned(), Some("top.tk".to_owned())),
                ("nk".to_owned(), None),
                ("u.nk".to_owned(), None),
                ("rk".to_owned(), Some("top.rk".to_owned())),
            ],
            "{language:?}"
        );
        assert_eq!(
            held_bodies(&found, "top"),
            [
                ("top.tk".to_owned(), true),
                ("top.rk".to_owned(), true),
                ("top.nk".to_owned(), false),
            ],
            "{language:?}"
        );
        assert_eq!(
            held_bodies(&found, "top.u"),
            [("top.u.nk".to_owned(), false)],
            "{language:?}"
        );
        for (simulator, _, version) in &references {
            let (icarus, verilator) = match language {
                Language::Verilog2005 => ("-g2005", "1364-2005"),
                Language::SystemVerilog => ("-g2012", "1800-2017"),
            };
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, &source, work.path(), index)
            } else {
                run_verilator_as(Some(verilator), &source, work.path(), index)
            };
            let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&ran), ["c=300 d=3 u.c=0"], "{simulator} {version}");
        }
    }
}

/// A `disable` of a task in the body of a function, by its name and
/// through a hierarchy: elaboration reads each, and holds the body of the
/// task as its target, as Icarus Verilog 13.0 reads and runs them in either
/// generation, ending the task and returning 0 from the function where its
/// body assigns 2; Verilator 5.054 refuses each, `Functions cannot invoke
/// tasks (IEEE 1800-2023 13.4)`. The disagreement is a row of
/// `docs/elaboration-coverage/disagreements/178-disable-of-a-task-in-a-function.md`.
#[test]
fn a_disable_of_a_task_in_a_function_is_read_by_icarus_and_refused_by_verilator() {
    const IN_A_FUNCTION: [&str; 2] = [
        concat!(
            "module top;\n",
            "  integer c = 0;\n",
            "  task tk;\n",
            "    begin : inner\n",
            "      forever begin #3; c = c + 100; end\n",
            "    end\n",
            "  endtask\n",
            "  function f;\n",
            "    input a;\n",
            "    begin\n",
            "      disable tk;\n",
            "      f = a + 1;\n",
            "    end\n",
            "  endfunction\n",
            "  initial tk;\n",
            "  initial begin\n",
            "    #12 c = c + f(1);\n",
            "    #10 $display(\"c=%0d\", c);\n",
            "    $finish(0);\n",
            "  end\n",
            "endmodule\n",
        ),
        concat!(
            "module top;\n",
            "  integer c = 0;\n",
            "  task tk;\n",
            "    begin : inner\n",
            "      forever begin #3; c = c + 100; end\n",
            "    end\n",
            "  endtask\n",
            "  function f;\n",
            "    input a;\n",
            "    begin\n",
            "      disable top.tk;\n",
            "      f = a + 1;\n",
            "    end\n",
            "  endfunction\n",
            "  initial tk;\n",
            "  initial begin\n",
            "    #12 c = c + f(1);\n",
            "    #10 $display(\"c=%0d\", c);\n",
            "    $finish(0);\n",
            "  end\n",
            "endmodule\n",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-in-a-function");
    let mut failures = Vec::new();
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let (icarus, _) = match language {
            Language::Verilog2005 => ("-g2005", "1364-2005"),
            Language::SystemVerilog => ("-g2012", "1800-2017"),
        };
        for (form, program) in IN_A_FUNCTION.iter().enumerate() {
            let parsed = language.parse(program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            let rendered = found.render();
            if !rendered.is_empty() {
                failures.push(format!(
                    "iapyx, read as {language:?}, reports the form {form}: {rendered}"
                ));
            }
            let held = disables_held(&found);
            if held.len() != 1 || held[0].1.as_deref() != Some("top.tk") {
                failures.push(format!(
                    "iapyx, read as {language:?}, holds the form {form} as {held:?}"
                ));
            }
            let path = work.path().join(format!("form{index}{form}.v"));
            fs::write(&path, program).expect("the source");
            for (simulator, _, version) in &references {
                if *simulator == "iverilog" {
                    let ran = run_iverilog_as(icarus, &path, work.path(), index * 2 + form)
                        .unwrap_or_else(|error| {
                            failures.push(format!("{simulator} {version}: {error}"));
                            String::new()
                        });
                    if lines(&ran) != ["c=300"] {
                        failures.push(format!(
                            "{simulator} {version}, read as {language:?}, runs the form {form} \
                             otherwise than recorded: {ran}"
                        ));
                    }
                } else {
                    let flags = reference_flags(simulator, language);
                    let (accepted, printed) = reference_stderr(
                        simulator,
                        &flags,
                        &path,
                        &work.path().join(format!("form{index}{form}.vvp")),
                    );
                    if accepted || !printed.contains("Functions cannot invoke tasks") {
                        failures.push(format!(
                            "{simulator} {version}, read as {language:?}, reads the form {form} \
                             otherwise than recorded: {printed}"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Whether a statement is among the statements a root holds, itself
/// included.
fn within(
    design: &iapyx::design::Design,
    root: iapyx::design::StmtId,
    wanted: iapyx::design::StmtId,
) -> bool {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if id == wanted {
            return true;
        }
        stack.extend(design.stmt(id).children());
    }
    false
}

/// Each `disable` the design holds with its name and, where it has a
/// target, the block it ends: the scope of the process that holds the block
/// and the block as the design writes it, or the path of the task whose
/// body holds it. Sorted, since the order of lowering is no part of what a
/// test records.
fn blocks_disabled(found: &Elaborated) -> Vec<(String, Option<String>)> {
    let design = &found.design;
    let mut held: Vec<(String, Option<String>)> = (0..design.stmts().len() as u32)
        .map(iapyx::design::StmtId::from)
        .filter_map(|id| match &design.stmt(id).kind {
            StmtKind::Disable { name, target } => Some((name.clone(), *target)),
            _ => None,
        })
        .map(|(name, target)| {
            let target = target.map(|target| {
                let body = design.subroutines().iter().find(|subroutine| {
                    subroutine
                        .body
                        .is_some_and(|body| within(design, body, target))
                });
                let holder = match body {
                    Some(task) => design.scope_path(task.own),
                    None => (0..design.processes().len() as u32)
                        .map(iapyx::design::ProcessId::from)
                        .find(|process| match design.process(*process).kind {
                            ProcessKind::Procedural { body, .. } => within(design, body, target),
                            _ => false,
                        })
                        .map(|process| design.scope_path(design.process(process).scope))
                        .unwrap_or_else(|| {
                            panic!("`disable {name};` names a statement in no process")
                        }),
                };
                format!("{holder} {}", design.stmt_text(target))
            });
            (name, target)
        })
        .collect();
    held.sort();
    held
}

/// A named block disabled by its name where the block does not enclose the
/// statement (IEEE 1800-2017 §9.6, §9.6.2): `monostable` is ended by its
/// name from another process of the module, as in example 7 of §9.6.2, and
/// from an instance around, which the name finds upward (§23.7.1);
/// `event_expr` is a sibling branch of a `fork` block, as in example 6;
/// `later` follows the statement in the block around both, and the
/// statement ends nothing; the `pulse` of each iteration of a loop generate
/// construct is ended by the statement the same iteration holds; and the
/// `pulse` of the body of the task `run` is ended by a sibling branch of
/// its `fork` block. The `control` branch is not disabled.
const BLOCKS_BY_NAME: &str = concat!(
    "module leaf;\n",
    "  integer n = 0;\n",
    "  initial begin : trigger\n",
    "    #1 disable monostable;\n",
    "    #5 n = 2;\n",
    "  end\n",
    "endmodule\n",
    "module top;\n",
    "  integer q = 0, r = 0, s = 0, t = 0, c = 0, m = 0, n = 0;\n",
    "  genvar i;\n",
    "  leaf u();\n",
    "  always begin : monostable\n",
    "    #250 q = 0;\n",
    "  end\n",
    "  initial begin\n",
    "    #2 disable monostable;\n",
    "    #3 q = 3;\n",
    "  end\n",
    "  initial fork\n",
    "    begin : event_expr\n",
    "      #10 r = 1;\n",
    "    end\n",
    "    begin : control\n",
    "      #10 t = 1;\n",
    "    end\n",
    "    #5 disable event_expr;\n",
    "  join\n",
    "  initial begin : outer\n",
    "    begin\n",
    "      disable later;\n",
    "      s = 1;\n",
    "    end\n",
    "    begin : later\n",
    "      #1 s = 2;\n",
    "    end\n",
    "  end\n",
    "  task run;\n",
    "    begin : body\n",
    "      fork\n",
    "        begin : waiter\n",
    "          #5 disable pulse;\n",
    "          n = 1;\n",
    "        end\n",
    "        begin : pulse\n",
    "          forever #2 c = c + 1;\n",
    "        end\n",
    "      join\n",
    "      $display(\"task end c=%0d n=%0d\", c, n);\n",
    "    end\n",
    "  endtask\n",
    "  for (i = 0; i < 2; i = i + 1) begin : g\n",
    "    initial begin : trigger\n",
    "      #1 disable pulse;\n",
    "    end\n",
    "    initial begin : pulse\n",
    "      forever #3 m = m + 1;\n",
    "    end\n",
    "  end\n",
    "  initial begin\n",
    "    run;\n",
    "    #20 $display(\"q=%0d r=%0d s=%0d t=%0d m=%0d u.n=%0d\", q, r, s, t, m, u.n);\n",
    "    $finish(0);\n",
    "  end\n",
    "endmodule\n",
);

/// A `disable` by the name of a named block that does not enclose the
/// statement ends that block, wherever the design declares it (IEEE
/// 1364-2005 clause 11; IEEE 1800-2017 §9.6, §9.6.2, §23.6, §23.7.1):
/// Icarus Verilog 13.0 and Verilator 5.054 run the program alike in
/// Verilog-2005 and in SystemVerilog, each block the statements name
/// stopping where it is disabled and the branch none names running on, and
/// elaboration holds each `disable` with its block, in the instance that
/// holds it, as its target.
#[test]
fn disables_of_a_block_by_name_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-of-a-block-by-name");
    let source = work.path().join("top.v");
    fs::write(&source, BLOCKS_BY_NAME).expect("the source");
    let monostable = "top begin : monostable #250 q = 0; end".to_owned();
    let pulse =
        |iteration: usize| format!("top.g[{iteration}] begin : pulse forever #3 m = m + 1; end");
    let mut expected = vec![
        ("monostable".to_owned(), Some(monostable.clone())),
        ("monostable".to_owned(), Some(monostable)),
        (
            "event_expr".to_owned(),
            Some("top begin : event_expr #10 r = 1; end".to_owned()),
        ),
        (
            "later".to_owned(),
            Some("top begin : later #1 s = 2; end".to_owned()),
        ),
        ("pulse".to_owned(), Some(pulse(0))),
        ("pulse".to_owned(), Some(pulse(1))),
        (
            "pulse".to_owned(),
            Some("top.run begin : pulse forever #2 c = c + 1; end".to_owned()),
        ),
    ];
    expected.sort();
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let parsed = language.parse(BLOCKS_BY_NAME);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{language:?}: {}",
            found.render()
        );
        assert!(
            found.design.is_complete(),
            "{language:?}: {}",
            found.render()
        );
        assert_eq!(blocks_disabled(&found), expected, "{language:?}");
        for (simulator, _, version) in &references {
            let (icarus, verilator) = match language {
                Language::Verilog2005 => ("-g2005", "1364-2005"),
                Language::SystemVerilog => ("-g2012", "1800-2017"),
            };
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, &source, work.path(), index)
            } else {
                run_verilator_as(Some(verilator), &source, work.path(), index)
            };
            let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(
                lines(&ran),
                ["q=3 r=0 s=2 t=1 m=0 u.n=2", "task end c=2 n=1"],
                "{simulator} {version}"
            );
        }
    }
}

/// A `disable` by the name of what is no block or task is refused, as both
/// references refuse it (IEEE 1800-2017 §9.6.2, A.6.5): a name nothing
/// declares is an error at the name, a variable and a genvar at the
/// statement, and each statement is held without a target.
#[test]
fn a_disable_by_name_of_what_is_no_block_or_task_is_refused_as_the_references_refuse_it() {
    const HEAD: &str = concat!(
        "module leaf; endmodule\n",
        "module top; integer x; genvar i;\n",
        "  leaf u();\n",
        "  if (1) begin : g integer y; end\n",
        "  initial begin : a\n",
        "    ",
    );
    let rows: [(&str, &str, &str, &str); 3] = [
        (
            "disable nope;",
            "nothing declares `nope`",
            "Cannot find scope nope in top.a",
            "Can't find definition of block/task: 'nope'",
        ),
        (
            "disable x;",
            "`x` does not name a block or a task for `disable`",
            "Cannot find scope x in top.a",
            "Found definition of 'x' as a VAR but expected a block/task",
        ),
        (
            "disable i;",
            "`i` names a genvar and cannot be disabled",
            "Cannot find scope i in top.a",
            "Found definition of 'i' as a VAR but expected a block/task",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-by-name-refused");
    let mut failures = Vec::new();
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        for (item, report, icarus, verilator) in rows {
            let program = format!("{HEAD}{item}\n  end\nendmodule\n");
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{item}: {}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            let rendered = found.render();
            if !rendered.contains(report) || found.unsupported().next().is_some() {
                failures.push(format!(
                    "iapyx, read as {language:?}, reads `{item}`: {rendered}"
                ));
            }
            let held = blocks_disabled(&found);
            let name = item
                .trim_start_matches("disable ")
                .trim_end_matches(';')
                .to_owned();
            if held != [(name, None)] {
                failures.push(format!(
                    "iapyx, read as {language:?}, holds `{item}` as {held:?}"
                ));
            }
            let path = work.path().join(format!("case{index}.v"));
            fs::write(&path, &program).expect("the source");
            for (simulator, _, version) in &references {
                let wanted = if *simulator == "iverilog" {
                    icarus
                } else {
                    verilator
                };
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("case{index}.vvp")),
                );
                if accepted || !printed.contains(wanted) {
                    failures.push(format!(
                        "{simulator} {version}, read as {language:?}, reads `{item}` otherwise \
                         than recorded: {printed}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A `disable` by the name of an instance, of the module around the
/// statement and of a generate block: each is refused, as IEEE 1800-2017
/// §9.6.2 gives a task or a named block as what a `disable` ends and
/// `disable top.u;` is refused already. Icarus Verilog 13.0 refuses the
/// instance and the module, `Cannot disable modules.`, and reads the
/// generate block, in either generation; Verilator 5.054 reads the instance
/// and the module, which end nothing, and refuses the generate block. The
/// disagreement is a row of
/// `docs/elaboration-coverage/disagreements/178-disable-by-name-of-an-instance-or-a-generate-block.md`.
#[test]
fn a_disable_by_name_of_an_instance_or_a_generate_block_is_read_apart_by_the_references() {
    const HEAD: &str = concat!(
        "module leaf; endmodule\n",
        "module top; integer x; genvar i;\n",
        "  leaf u();\n",
        "  if (1) begin : g integer y; end\n",
        "  initial begin : a\n",
        "    ",
    );
    /// What a reference makes of a statement: whether it reads it, and
    /// the text of its refusal where it does not.
    type Read = (bool, Option<&'static str>);
    let rows: [(&str, &str, Read, Read); 3] = [
        (
            "disable u;",
            "`u` names an instance and cannot be disabled",
            (false, Some("Cannot disable modules.")),
            (true, None),
        ),
        (
            "disable top;",
            "`top` names an instance and cannot be disabled",
            (false, Some("Cannot disable modules.")),
            (true, None),
        ),
        (
            "disable g;",
            "`g` names a generate block and cannot be disabled",
            (true, None),
            (false, Some("Generate block referenced by disable")),
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-by-name-apart");
    let mut failures = Vec::new();
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let (icarus, verilator) = match language {
            Language::Verilog2005 => ("-g2005", "1364-2005"),
            Language::SystemVerilog => ("-g2012", "1800-2017"),
        };
        for (item, report, icarus_read, verilator_read) in rows {
            let (icarus_reads, icarus_text) = icarus_read;
            let (verilator_reads, verilator_text) = verilator_read;
            let program = format!("{HEAD}{item}\n    $display(\"after\");\n  end\nendmodule\n");
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{item}: {}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            let rendered = found.render();
            if !rendered.contains(report) || found.unsupported().next().is_some() {
                failures.push(format!(
                    "iapyx, read as {language:?}, reads `{item}`: {rendered}"
                ));
            }
            let path = work.path().join(format!("case{index}.v"));
            fs::write(&path, &program).expect("the source");
            for (simulator, _, version) in &references {
                let reads = if *simulator == "iverilog" {
                    icarus_reads
                } else {
                    verilator_reads
                };
                let text = if *simulator == "iverilog" {
                    icarus_text
                } else {
                    verilator_text
                };
                if reads {
                    let ran = if *simulator == "iverilog" {
                        run_iverilog_as(icarus, &path, work.path(), index)
                    } else {
                        run_verilator_as(Some(verilator), &path, work.path(), index)
                    };
                    match ran {
                        Ok(ran) if lines(&ran) == ["after"] => {}
                        Ok(ran) => failures.push(format!(
                            "{simulator} {version}, read as {language:?}, runs `{item}` \
                             otherwise than recorded: {ran}"
                        )),
                        Err(error) => failures.push(format!(
                            "{simulator} {version}, read as {language:?}, refuses `{item}`: \
                             {error}"
                        )),
                    }
                } else {
                    let flags = reference_flags(simulator, language);
                    let (accepted, printed) = reference_stderr(
                        simulator,
                        &flags,
                        &path,
                        &work.path().join(format!("case{index}.vvp")),
                    );
                    if accepted || !printed.contains(text.expect("a refusal has its text")) {
                        failures.push(format!(
                            "{simulator} {version}, read as {language:?}, reads `{item}` \
                             otherwise than recorded: {printed}"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A `disable` of a named block in the body of a function, by its name:
/// IEEE 1800-2017 §9.6.2 lets a `disable` in a function disable named
/// blocks and forbid it only for functions and, as undefined, for the block
/// or the task that called the function. Elaboration reads it and holds
/// the block as the target, as Icarus Verilog 13.0 reads and runs it in
/// either generation, ending the block and returning 0 from the function
/// where its body assigns 2; Verilator 5.054 refuses it, `Functions cannot
/// invoke tasks (IEEE 1800-2023 13.4)`. The disagreement is a row of
/// `docs/elaboration-coverage/disagreements/178-disable-of-a-block-in-a-function.md`.
#[test]
fn a_disable_of_a_block_in_a_function_is_read_by_icarus_and_refused_by_verilator() {
    const IN_A_FUNCTION: &str = concat!(
        "module top;\n",
        "  integer c = 0;\n",
        "  initial begin : b\n",
        "    forever begin #3; c = c + 1; end\n",
        "  end\n",
        "  function f;\n",
        "    input a;\n",
        "    begin\n",
        "      disable b;\n",
        "      f = a + 1;\n",
        "    end\n",
        "  endfunction\n",
        "  initial begin\n",
        "    #11 c = c + f(1);\n",
        "    #10 $display(\"c=%0d\", c);\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-of-a-block-in-a-function");
    let mut failures = Vec::new();
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let (icarus, _) = match language {
            Language::Verilog2005 => ("-g2005", "1364-2005"),
            Language::SystemVerilog => ("-g2012", "1800-2017"),
        };
        let parsed = language.parse(IN_A_FUNCTION);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        let rendered = found.render();
        if !rendered.is_empty() {
            failures.push(format!(
                "iapyx, read as {language:?}, reports the statement: {rendered}"
            ));
        }
        let held = blocks_disabled(&found);
        if held
            != [(
                "b".to_owned(),
                Some("top begin : b forever begin #3; c = c + 1; end end".to_owned()),
            )]
        {
            failures.push(format!(
                "iapyx, read as {language:?}, holds the statement as {held:?}"
            ));
        }
        let path = work.path().join(format!("form{index}.v"));
        fs::write(&path, IN_A_FUNCTION).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let ran =
                    run_iverilog_as(icarus, &path, work.path(), index).unwrap_or_else(|error| {
                        failures.push(format!("{simulator} {version}: {error}"));
                        String::new()
                    });
                if lines(&ran) != ["c=3"] {
                    failures.push(format!(
                        "{simulator} {version}, read as {language:?}, runs the program \
                         otherwise than recorded: {ran}"
                    ));
                }
            } else {
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("form{index}.vvp")),
                );
                if accepted || !printed.contains("Functions cannot invoke tasks") {
                    failures.push(format!(
                        "{simulator} {version}, read as {language:?}, reads the program \
                         otherwise than recorded: {printed}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
