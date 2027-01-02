//! A variable a block declares inherits the lifetime of the scope it stands
//! in when it writes none (IEEE 1800-2017 §6.21): `automatic` in a module
//! declared `automatic` and in a task or a function declared `automatic` or
//! written in one, `static` otherwise. An automatic block variable is
//! created when the block is entered, and its declaration assignment is the
//! blocking assignment it stands for, the first statement of the block,
//! made on each entry as a `for` header's is (§12.7.1); in a `fork` block
//! it runs before the branches fork (A.6.3). Icarus Verilog 13.0 and
//! Verilator read a block variable of an `automatic` task or function so,
//! at each call, where elaboration held a static initializer of the
//! instance, and a declaration of a `fork` block so, before the branches.
//! They part on a block variable of an `automatic` module, which Icarus
//! Verilog reads as static, and on a block variable of a `static` task of
//! one, which Verilator refuses: `docs/elaboration-coverage.md` records the
//! first in its table of disagreements and the second under
//! `elaboration-coverage/disagreements/`.

use super::*;

/// A program, what each reference prints of it, and what the design holds
/// of it: the text of each procedural process and of the body of each
/// subroutine a call reaches, and the objects the design marks `automatic`.
struct Program {
    name: &'static str,
    source: &'static str,
    printed: &'static [&'static str],
    held: &'static [&'static str],
    automatic: &'static [&'static str],
}

/// Both references read a variable of a block in an `automatic` task or
/// function, and a declaration of a `fork` block, as the standard does:
/// the declaration assignment is made on each entry, at each call, and
/// before the branches fork. Elaboration lowers each so, and holds no
/// static initializer of it: it held `i = k` as one, reading the argument
/// of the subroutine before any call did.
const SUBROUTINES: Program = Program {
    name: "a block variable of an automatic task or function",
    source: concat!(
        "module top;\n",
        "  function automatic int f(input int k);\n",
        "    begin : b\n",
        "      int i = k + 10;\n",
        "      f = i;\n",
        "    end\n",
        "  endfunction\n",
        "  task automatic t(input int k);\n",
        "    begin : b\n",
        "      int i = k;\n",
        "      #1 $display(\"t k=%0d i=%0d\", k, i);\n",
        "    end\n",
        "  endtask\n",
        "  task automatic w(input int k);\n",
        "    fork : f\n",
        "      int i = k;\n",
        "      #1 $display(\"a k=%0d i=%0d\", k, i);\n",
        "      #2 $display(\"b k=%0d i=%0d\", k, i);\n",
        "    join\n",
        "  endtask\n",
        "  initial begin\n",
        "    $display(\"f=%0d %0d\", f(1), f(2));\n",
        "    t(1); t(2);\n",
        "    w(1); w(2);\n",
        "  end\n",
        "endmodule\n",
    ),
    printed: &[
        "a k=1 i=1",
        "a k=2 i=2",
        "b k=1 i=1",
        "b k=2 i=2",
        "f=11 12",
        "t k=1 i=1",
        "t k=2 i=2",
    ],
    held: &[
        "begin $display(\"f=%0d %0d\", f(1), f(2)); t(1); t(2); w(1); w(2); end",
        "begin : b i = k + 10; f = i; end",
        "begin : b i = k; #1 $display(\"t k=%0d i=%0d\", k, i); end",
        concat!(
            "fork : f (entry: i = k;) #1 $display(\"a k=%0d i=%0d\", k, i); ",
            "#2 $display(\"b k=%0d i=%0d\", k, i); join"
        ),
    ],
    automatic: &[
        "top.f.b.i",
        "top.f.f",
        "top.f.k",
        "top.t.b.i",
        "top.t.k",
        "top.w.f.i",
        "top.w.k",
    ],
};

/// Both references read a variable of a block in an `automatic` module as
/// the standard does, made on each entry of the block: a block inside a
/// block and a `fork` block.
const MODULE: Program = Program {
    name: "a block variable of an automatic module",
    source: concat!(
        "module automatic top;\n",
        "  int m = 1;\n",
        "  initial begin : outer\n",
        "    int a = m + 1;\n",
        "    begin : inner\n",
        "      int b = a + 1;\n",
        "      $display(\"a=%0d b=%0d\", a, b);\n",
        "    end\n",
        "  end\n",
        "  initial fork : f\n",
        "    int i = 2;\n",
        "    #1 $display(\"a i=%0d\", i);\n",
        "    #2 $display(\"b i=%0d\", i);\n",
        "  join\n",
        "  initial begin : live\n",
        "    int h = 7;\n",
        "    #4 $display(\"h=%0d\", h);\n",
        "  end\n",
        "endmodule\n",
    ),
    printed: &["a i=2", "a=2 b=3", "b i=2", "h=7"],
    held: &[
        "begin : live h = 7; #4 $display(\"h=%0d\", h); end",
        concat!(
            "begin : outer a = m + 1; begin : inner b = a + 1; ",
            "$display(\"a=%0d b=%0d\", a, b); end end"
        ),
        "fork : f (entry: i = 2;) #1 $display(\"a i=%0d\", i); #2 $display(\"b i=%0d\", i); join",
        "m = 1;",
    ],
    automatic: &["top.f.i", "top.live.h", "top.outer.a", "top.outer.inner.b"],
};

/// What the design holds of a program: the text of each process it
/// schedules, a static variable initializer and a procedural process alike,
/// and of the body of each subroutine a call reaches, sorted; and whether
/// each object a path names is marked `automatic`.
fn holds(source: &str) -> (Vec<String>, Vec<String>, String) {
    let parsed = Language::SystemVerilog.parse(source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let design = &found.design;
    let mut held: Vec<String> = design
        .roots()
        .iter()
        .flat_map(|root| design.processes_of(*root))
        .filter_map(|process| match &design.process(process).kind {
            ProcessKind::Procedural { body, .. } => Some(design.stmt_text(*body)),
            _ => None,
        })
        .collect();
    held.extend(
        design
            .subroutines()
            .iter()
            .filter_map(|subroutine| Some(design.stmt_text(subroutine.body?))),
    );
    held.sort();
    let mut automatic = Vec::new();
    for number in 0..design.scopes().len() {
        for &object in &design
            .scope(iapyx::design::ScopeId::from(number as u32))
            .objects
        {
            if design.object(object).automatic {
                automatic.push(design.object_path(object));
            }
        }
    }
    automatic.sort();
    (held, automatic, found.render())
}

/// A variable of a block in an `automatic` scope, a task's, a function's
/// or a module's, is automatic and its declaration assignment is made on
/// each entry, as both references run it.
#[test]
fn an_automatic_block_variable_initializes_at_each_entry_as_the_references_run_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "automatic-block-variable");
    let mut failures = Vec::new();
    for (index, program) in [&SUBROUTINES, &MODULE].into_iter().enumerate() {
        let (held, automatic, rendered) = holds(program.source);
        let wanted: Vec<String> = program.held.iter().map(|line| line.to_string()).collect();
        if held != wanted {
            failures.push(format!(
                "{}: iapyx holds {held:?}, wanted {wanted:?}: {rendered}",
                program.name
            ));
        }
        let paths: Vec<String> = program
            .automatic
            .iter()
            .map(|path| path.to_string())
            .collect();
        if automatic != paths {
            failures.push(format!(
                "{}: iapyx marks {automatic:?} automatic, wanted {paths:?}: {rendered}",
                program.name
            ));
        }
        if !rendered.is_empty() {
            failures.push(format!("{}: iapyx reports: {rendered}", program.name));
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program.source).expect("the source");
        let mut wanted: Vec<String> = program
            .printed
            .iter()
            .map(|line| line.to_string())
            .collect();
        wanted.sort();
        for (simulator, _, version) in &references {
            let printed = match *simulator {
                "iverilog" => run_iverilog_as("-g2012", &source, work.path(), index),
                _ => run_verilator_as(Some("1800-2017"), &source, work.path(), index),
            }
            .unwrap_or_else(|error| {
                failures.push(format!("{}, {simulator}: {error}", program.name));
                String::new()
            });
            if lines(&printed) != wanted {
                failures.push(format!(
                    "{}, {simulator} {version}: printed {printed:?}, wanted {wanted:?}",
                    program.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A block variable of a `static` task of an `automatic` module inherits
/// the lifetime of the task, static: its declaration assignment
/// initializes it once, before the processes start, as it does in a static
/// module, and the design does not mark it `automatic`. Icarus Verilog 13.0
/// reads it so, with a warning that the static variable's initialization
/// requires an explicit lifetime; Verilator refuses the initializer, which
/// here reads an argument of the task. IEEE 1800 §6.21 requires `static` to
/// be written on such a declaration, which elaboration does not check.
#[test]
fn a_block_variable_of_a_static_task_of_an_automatic_module_is_static_as_icarus_reads_it() {
    let source = concat!(
        "module automatic top;\n",
        "  task static t(input int k);\n",
        "    begin : b\n",
        "      int i = k;\n",
        "      #1 $display(\"t k=%0d i=%0d\", k, i);\n",
        "    end\n",
        "  endtask\n",
        "  initial begin t(1); t(2); end\n",
        "endmodule\n",
    );
    let (held, automatic, rendered) = holds(source);
    let wanted = [
        "begin : b #1 $display(\"t k=%0d i=%0d\", k, i); end",
        "begin t(1); t(2); end",
        "i = k;",
    ];
    assert_eq!(held, wanted, "{rendered}");
    assert!(automatic.is_empty(), "{rendered}");
    assert!(rendered.is_empty(), "{rendered}");
    let references = references();
    let work = Scratch::new("iapyx-elab", "static-task-block-variable");
    let path = work.path().join("case.sv");
    fs::write(&path, source).expect("the source");
    let mut failures = Vec::new();
    for (simulator, _, version) in &references {
        match *simulator {
            "iverilog" => {
                let printed = run_iverilog_as("-g2012", &path, work.path(), 0)
                    .unwrap_or_else(|error| panic!("iverilog {version} refuses it: {error}"));
                if lines(&printed) != ["t k=1 i=0", "t k=2 i=0"] {
                    failures.push(format!("iverilog {version} printed {printed:?}"));
                }
            }
            _ => match build_verilator_as(Some("1800-2017"), &path, work.path(), 0) {
                Ok(_) => failures.push(format!("verilator {version} reads the program")),
                Err(error) if error.contains("Static variable initializer") => {}
                Err(error) => failures.push(format!("verilator {version}: {error}")),
            },
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// No hierarchical name reaches an automatic variable of a block (IEEE
/// 1800 §6.21), where both references read one of a sequential block of an
/// `automatic` module.
#[test]
fn a_hierarchical_name_of_an_automatic_block_variable_is_refused_where_both_references_read_it() {
    let source = concat!(
        "module automatic top;\n",
        "  initial begin : live\n",
        "    int h = 7;\n",
        "    #4;\n",
        "  end\n",
        "  initial #3 $display(\"%0d\", top.live.h);\n",
        "endmodule\n",
    );
    let (_, _, rendered) = holds(source);
    assert!(
        rendered.contains("no hierarchical name reaches it"),
        "{rendered}"
    );
    let work = Scratch::new("iapyx-elab", "automatic-block-variable-by-path");
    let path = work.path().join("case.sv");
    fs::write(&path, source).expect("the source");
    let mut failures = Vec::new();
    for (simulator, _, version) in &references() {
        let printed = match *simulator {
            "iverilog" => run_iverilog_as("-g2012", &path, work.path(), 0),
            _ => run_verilator_as(Some("1800-2017"), &path, work.path(), 0),
        };
        match printed {
            Ok(printed) if lines(&printed) == ["7"] => {}
            other => failures.push(format!("{simulator} {version}: {other:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The references check the actual argument to a hierarchical call on
/// procedural assign, the index on force, and an automatic task's for
/// variable on an NBA. A nonblocking write to a module variable samples
/// the index immediately. Verilator also accepts the force RHS (see the
/// disagreement record).
#[test]
fn the_references_check_the_lifetime_of_assignment_operands() {
    let work = Scratch::new("iapyx-elab", "automatic-assignment-operands");
    let references = references();
    let task_program = |statement: &str| {
        format!(
            "module child; function int same(input int k); return k; endfunction endmodule
         module top; child u(); int s; reg [3:0] r; wire [3:0] w;
           task automatic t; begin : b int a = 1; {statement} end endtask
           initial t();
         endmodule"
        )
    };
    let loop_nba = "for (int i = 0; i < 1; i++) i <= #3 7;";
    for (index, (source, ours_ok, icarus_ok, verilator_ok)) in [
        (task_program("assign s = u.same(a);"), false, false, false),
        (task_program("force s = u.same(a);"), false, false, true),
        (task_program("force w[a] = 1'b1;"), false, false, false),
        (task_program(loop_nba), false, false, false),
        (
            format!("module top; initial {loop_nba} endmodule"),
            false,
            true,
            false,
        ),
        (task_program("r[a] <= 1'b1;"), true, true, true),
    ]
    .into_iter()
    .enumerate()
    {
        let (_, _, diagnostics) = holds(&source);
        assert_eq!(diagnostics.is_empty(), ours_ok, "{source}: {diagnostics}");
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &source).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
            let expected = if *simulator == "iverilog" {
                icarus_ok
            } else {
                verilator_ok
            };
            assert_eq!(accepted, expected, "{source}, {version}: {stderr}");
        }
    }
}

#[test]
fn a_join_none_child_keeps_its_enclosing_call_as_verilator_runs_it() {
    let program = r#"module top;
        task automatic t(input int k);
            begin : outer
                int saved = k;
                fork #1 $display("saved=%0d", saved); join_none
            end
        endtask
        initial begin t(1); t(2); #2; end
    endmodule"#;
    let (held, automatic, diagnostics) = holds(program);
    assert!(diagnostics.is_empty(), "{diagnostics}");
    assert_eq!(automatic, ["top.t.k", "top.t.outer.saved"]);
    assert!(held.iter().any(|body| body
        == r#"begin : outer saved = k; fork #1 $display("saved=%0d", saved); join_none end"#));

    let work = Scratch::new("iapyx-elab", "enclosing-fork-activation");
    let path = work.path().join("top.sv");
    fs::write(&path, program).unwrap();
    for (simulator, _, version) in references() {
        if simulator == "iverilog" {
            // The compiler accepts this; the pinned vvp aborts on return from the fork.
            let (accepted, stderr) = reference_stderr(
                simulator,
                &["-g2012", "-s", "top"],
                &path,
                &work.path().join("model"),
            );
            assert!(accepted, "{version}: {stderr}");
        } else {
            let printed = run_verilator_as(Some("1800-2017"), &path, work.path(), 0).unwrap();
            assert_eq!(lines(&printed), ["saved=1", "saved=2"], "{version}");
        }
    }
}

#[test]
fn a_monitor_of_an_automatic_variable_is_rejected_as_vvp_rejects_it() {
    let source = r#"module top;
        task automatic t;
            begin : b int a = 1; $monitor("a=%0d", a); end
        endtask
        initial t();
    endmodule"#;
    let (_, _, diagnostics) = holds(source);
    assert!(
        diagnostics.contains("`a` is an automatic variable"),
        "{diagnostics}"
    );

    let work = Scratch::new("iapyx-elab", "monitor-automatic-argument");
    let path = work.path().join("top.sv");
    let model = work.path().join("monitor.vvp");
    fs::write(&path, source).unwrap();
    // Icarus diagnoses the operand when vvp registers the monitor.
    for (simulator, _, version) in references() {
        if simulator == "iverilog" {
            let (compiled, stderr) =
                reference_stderr(simulator, &["-g2012", "-s", "top"], &path, &model);
            assert!(compiled, "{version}: {stderr}");
            let output = Command::new("vvp").arg(&model).output().unwrap();
            assert_eq!(output.status.code(), Some(1), "{version}: {output:?}");
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("automatic variable"),
                "{version}: {output:?}"
            );
        }
    }
}
