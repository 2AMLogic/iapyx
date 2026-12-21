//! The elaborator: what a design holds after elaboration, where every
//! part of it came from, and what is reported.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iapyx::design::{
    BinaryOp, CaseKind, Code, Const, Construct, DefKind, Dim, Direction, Edge, Element, ExprId,
    ExprKind, ExprKind::*, Found, GateKind, NetType, ObjKind, ProcessKind, Qualifier, Section,
    Select, Severity, SourceUnit, StmtId, StmtKind, Strength, TimeUnit, UnaryOp, VectorKind,
};
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx_preproc::{preprocess_with, Loader, Options as Preprocess, Preprocessed};
use iapyx_syntax::{parse, Language};
use iapyx_value::{Bit, Vec4};

#[path = "typing_common/mod.rs"]
mod typing;

/// Elaborates text read as Verilog-2005 from one file.
fn plain(text: &str) -> Elaborated {
    let unit = SourceUnit::file("top.v", Arc::from(text));
    elaborate(vec![SourceFile::with_source(parse(text), unit)], None)
}

/// Elaborates text read as IEEE 1800 from one file.
fn systemverilog(text: &str) -> Elaborated {
    let unit = SourceUnit::file("top.sv", Arc::from(text));
    elaborate(
        vec![SourceFile::with_source(
            Language::SystemVerilog.parse(text),
            unit,
        )],
        None,
    )
}

/// Sources held in memory, so a test needs no files on disk.
#[derive(Default)]
struct Memory(BTreeMap<String, String>);

impl Memory {
    fn new(sources: &[(&str, &str)]) -> Self {
        Memory(
            sources
                .iter()
                .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
                .collect(),
        )
    }

    fn run(&self, files: &[&str]) -> Preprocessed {
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        preprocess_with(self, &files, &Preprocess::default())
    }
}

impl Loader for Memory {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0
            .get(path.to_string_lossy().as_ref())
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
    }

    fn exists(&self, path: &Path) -> bool {
        self.0.contains_key(path.to_string_lossy().as_ref())
    }
}

/// Preprocesses sources read as Verilog-2005 and elaborates the result.
fn preprocessed(sources: &[(&str, &str)], files: &[&str]) -> Elaborated {
    let out = Memory::new(sources).run(files);
    assert!(
        !out.has_errors(),
        "the preprocessor reported: {:?}",
        out.diagnostics
    );
    let unit = SourceUnit::preprocessed(Arc::from(out.text.as_str()), Arc::new(out.map));
    elaborate(vec![SourceFile::with_source(parse(&out.text), unit)], None)
}

/// Every diagnostic rendered, one per line.
fn lines(found: &Elaborated) -> Vec<String> {
    found.render().lines().map(str::to_owned).collect()
}

/// The diagnostics of a severity, as `position: message`.
fn problems(found: &Elaborated, severity: Severity) -> Vec<String> {
    found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == severity)
        .map(|diagnostic| {
            let position = diagnostic.loc.and_then(|loc| found.design.position(loc));
            format!(
                "{}: {}",
                position.map_or_else(|| "<design>".to_owned(), |position| position.to_string()),
                diagnostic.message
            )
        })
        .collect()
}

fn instance(found: &Elaborated, path: &str) -> iapyx::design::InstanceId {
    match found.design.find(path) {
        Some(Found::Instance(instance)) => instance,
        other => panic!("`{path}` is {other:?}, not an instance"),
    }
}

fn object(found: &Elaborated, path: &str) -> iapyx::design::ObjectId {
    match found.design.find(path) {
        Some(Found::Object(object)) => object,
        other => panic!("`{path}` is {other:?}, not an object"),
    }
}

fn names(found: &Elaborated, path: &str) -> Vec<String> {
    found
        .design
        .objects_of(instance(found, path))
        .iter()
        .map(|object| found.design.object(*object).name.clone())
        .collect()
}

/// The assignments of every continuous assignment of an instance.
fn assigns(found: &Elaborated, path: &str) -> Vec<(ExprId, ExprId)> {
    let mut all = Vec::new();
    for process in found.design.processes_of(instance(found, path)) {
        if let ProcessKind::Continuous { assigns, .. } = &found.design.process(process).kind {
            all.extend(assigns.iter().map(|a| (a.lhs, a.rhs)));
        }
    }
    assert!(!all.is_empty(), "`{path}` has no continuous assignment");
    all
}

/// The construct and the statement of the `index`th procedural process of
/// an instance.
fn procedural(found: &Elaborated, path: &str, index: usize) -> (Construct, StmtId) {
    found
        .design
        .processes_of(instance(found, path))
        .filter_map(|process| match &found.design.process(process).kind {
            ProcessKind::Procedural { construct, body } => Some((*construct, *body)),
            _ => None,
        })
        .nth(index)
        .unwrap_or_else(|| panic!("`{path}` has no procedural process {index}"))
}

fn expr(found: &Elaborated, id: ExprId) -> &iapyx::design::Expr {
    found.design.expr(id)
}

fn stmt(found: &Elaborated, id: StmtId) -> &iapyx::design::Stmt {
    found.design.stmt(id)
}

/// The object an expression names.
fn refers(found: &Elaborated, id: ExprId) -> String {
    match &expr(found, id).kind {
        Ref(object) => found.design.object(*object).name.clone(),
        kind => panic!("`{kind:?}` names no object"),
    }
}

/// The width, the bits and the signedness of an integer constant.
fn integer(found: &Elaborated, id: ExprId) -> (u32, String, bool) {
    match &expr(found, id).kind {
        Const(Const::Int { value, signed }) => (value.width(), value.to_string(), *signed),
        kind => panic!("`{kind:?}` is not an integer"),
    }
}

/// Every object a statement tree reads or writes, in source order.
fn references(found: &Elaborated, id: StmtId, out: &mut Vec<iapyx::design::ObjectId>) {
    for expr in stmt(found, id).exprs() {
        expression(found, expr, out);
    }
    for child in stmt(found, id).children() {
        references(found, child, out);
    }
}

fn expression(found: &Elaborated, id: ExprId, out: &mut Vec<iapyx::design::ObjectId>) {
    if let Ref(object) = &expr(found, id).kind {
        out.push(*object);
    }
    for operand in expr(found, id).operands() {
        expression(found, operand, out);
    }
}

// ---- what a design holds --------------------------------------------------

#[test]
fn a_design_holds_its_instances_their_objects_and_their_processes() {
    let found = plain(concat!(
        "module top(input wire clk, input wire [3:0] d, output reg [3:0] q, output wire y);\n",
        "  wire n;\n",
        "  reg [7:0] count;\n",
        "  sub u1 (.a(clk), .y(n));\n",
        "  always @(posedge clk) begin q <= d; count <= count + 8'd1; end\n",
        "  assign y = ^q & n;\n",
        "endmodule\n",
        "module sub(input a, output y); assign y = ~a; endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    assert!(found.design.is_complete());
    let design = &found.design;
    let [top] = design.roots()[..] else {
        panic!("one top-level instance, found {:?}", design.roots());
    };
    assert_eq!(design.instance_path(top), "top");
    assert_eq!(design.def(design.instance(top).def).name, "top");
    assert_eq!(names(&found, "top"), ["clk", "d", "q", "y", "n", "count"]);
    assert_eq!(names(&found, "top.u1"), ["a", "y"]);
    assert_eq!(design.instance_path(instance(&found, "top.u1")), "top.u1");

    let d = object(&found, "top.d");
    let d = design.object(d);
    assert_eq!(d.port, Some(Direction::Input));
    assert_eq!(design.r#type(d.ty).width(), Some(4));
    assert_eq!(design.r#type(d.ty).to_string(), "logic [3:0]");
    assert!(!d.implicit);
    let q = design.object(object(&found, "top.q"));
    assert_eq!((q.port, &q.kind), (Some(Direction::Output), &ObjKind::Var));
    let count = design.object(object(&found, "top.count"));
    assert_eq!(design.r#type(count.ty).width(), Some(8));
    assert_eq!(count.port, None);
    assert_eq!(design.object_path(object(&found, "top.count")), "top.count");
    assert_eq!(design.object_path(object(&found, "top.u1.y")), "top.u1.y");
    assert_eq!(
        design.find("top.u1"),
        Some(Found::Instance(instance(&found, "top.u1")))
    );
    assert!(design.find("top.u1.q").is_none());
    assert!(design.find("bot").is_none());

    let processes: Vec<&iapyx::design::Process> = design
        .processes_of(top)
        .map(|id| design.process(id))
        .collect();
    assert_eq!(processes.len(), 2);
    assert!(matches!(processes[1].kind, ProcessKind::Continuous { .. }));

    let (construct, body) = procedural(&found, "top", 0);
    assert_eq!(construct, Construct::Always);
    let StmtKind::Event { control, body } = &stmt(&found, body).kind else {
        panic!("the always opens with an event control");
    };
    assert!(!control.implicit);
    assert_eq!(control.items.len(), 1);
    assert_eq!(control.items[0].edge, Some(Edge::Posedge));
    assert_eq!(refers(&found, control.items[0].expr), "clk");
    let StmtKind::Block { name: None, stmts } = &stmt(&found, body.unwrap()).kind else {
        panic!("a sequential block");
    };
    assert_eq!(stmts.len(), 2);
    let StmtKind::Assign {
        blocking,
        lhs,
        rhs,
        control,
    } = &stmt(&found, stmts[1]).kind
    else {
        panic!("an assignment");
    };
    assert!(!blocking && control.is_none());
    assert_eq!(refers(&found, *lhs), "count");
    let Binary { op, lhs, rhs } = &expr(&found, *rhs).kind else {
        panic!("a sum");
    };
    assert_eq!(*op, BinaryOp::Add);
    assert_eq!(refers(&found, *lhs), "count");
    assert_eq!(integer(&found, *rhs), (8, "00000001".to_owned(), false));
    assert_eq!(design.stmt_text(stmts[1]), "count <= count + 8'd1;");

    let [(lhs, rhs)] = assigns(&found, "top")[..] else {
        panic!("one continuous assignment");
    };
    assert_eq!(refers(&found, lhs), "y");
    assert_eq!(design.expr_text(rhs), "^q & n");
    let Binary { op, .. } = &expr(&found, rhs).kind else {
        panic!("an `and`");
    };
    assert_eq!(*op, BinaryOp::BitAnd);

    let [(lhs, rhs)] = assigns(&found, "top.u1")[..] else {
        panic!("one continuous assignment");
    };
    assert_eq!(refers(&found, lhs), "y");
    assert_eq!(design.expr_text(rhs), "~a");
    assert_eq!(problems(&found, Severity::Warning), Vec::<String>::new());
}

#[test]
fn every_statement_of_verilog_2005_lowers_to_a_tree() {
    let found = plain(concat!(
        "module top;\n",
        "  reg [3:0] r;\n",
        "  reg mem [0:7];\n",
        "  integer i;\n",
        "  event ev;\n",
        "  wire w;\n",
        "  initial begin : outer\n",
        "    r = 4'd3;\n",
        "    r <= r;\n",
        "    r = #2 r;\n",
        "    r <= @(negedge w) r;\n",
        "    if (r) r = 1; else r = 2;\n",
        "    case (r) 1, 2: r = 3; default: r = 4; endcase\n",
        "    casez (r) 2'b1?: r = 3; endcase\n",
        "    casex (r) 1'bx: r = 3; endcase\n",
        "    for (i = 0; i < 4; i = i + 1) r = r + 1;\n",
        "    while (i) i = i - 1;\n",
        "    repeat (3) #1 r = 1;\n",
        "    forever @w r = ~r;\n",
        "    wait (w) -> ev;\n",
        "    begin : inner r = 0; disable inner; end\n",
        "    fork r = 1; r = 2; join\n",
        "    assign r = 1;\n",
        "    deassign r;\n",
        "    force r = 0;\n",
        "    release r;\n",
        "    $display(\"v=%0d\", r);\n",
        "    $finish;\n",
        "    mem[i] = r[i +: 2];\n",
        "    r[2] = mem[3];\n",
        "    ;\n",
        "    r = {r[1:0], {2{w, r[0]}}};\n",
        "    r = (r) ? r[1] : mem[0][1];\n",
        "    disable outer;\n",
        "  end\n",
        "  initial #1;\n",
        "  initial @(w or posedge r[0]);\n",
        "  always @* r = w;\n",
        "  always @(*) r = w;\n",
        "  always #5 r = 1;\n",
        "  assign #(1, 2:3:4) w = r[0], w = r[1];\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    assert!(found.design.is_complete());
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { name, stmts } = &stmt(&found, body).kind else {
        panic!("the block `outer`");
    };
    assert_eq!(name.as_deref(), Some("outer"));
    assert_eq!(stmts.len(), 27);
    let text: Vec<String> = stmts.iter().map(|id| found.design.stmt_text(*id)).collect();
    for (found, wanted) in text.iter().zip(EXPECTED) {
        assert_eq!(found, wanted, "{found:?} is not {wanted:?}");
    }
    assert_eq!(text.len(), EXPECTED.len());
    const EXPECTED: [&str; 27] = [
        "r = 4'd3;",
        "r <= r;",
        "r = #2 r;",
        "r <= @(negedge w) r;",
        "if (r) r = 1; else r = 2;",
        "case (r) 1, 2: r = 3; default: r = 4; endcase",
        "casez (r) 2'b1z: r = 3; endcase",
        "casex (r) 1'bx: r = 3; endcase",
        "for (i = 0; i < 4; i = i + 1) r = r + 1;",
        "while (i) i = i - 1;",
        "repeat (3) #1 r = 1;",
        "forever @(w) r = ~r;",
        "wait (w) -> ev;",
        "begin : inner r = 0; disable inner; end",
        "fork r = 1; r = 2; join",
        "assign r = 1;",
        "deassign r;",
        "force r = 0;",
        "release r;",
        "$display(\"v=%0d\", r);",
        "$finish();",
        "mem[i] = r[i +: 2];",
        "r[2] = mem[3];",
        ";",
        "r = {r[1:0], {2{w, r[0]}}};",
        "r = r ? r[1] : mem[0][1];",
        "disable outer;",
    ];
    let StmtKind::Case {
        kind,
        arms,
        default,
        ..
    } = &stmt(&found, stmts[5]).kind
    else {
        panic!("a case");
    };
    assert_eq!(*kind, CaseKind::Case);
    assert_eq!(arms.len(), 1);
    assert_eq!(arms[0].patterns.len(), 2);
    assert!(default.is_some());
    let StmtKind::Block { name, stmts: inner } = &stmt(&found, stmts[13]).kind else {
        panic!("the block `inner`");
    };
    assert_eq!(name.as_deref(), Some("inner"));
    let StmtKind::Disable { name, target } = &stmt(&found, inner[1]).kind else {
        panic!("a disable");
    };
    assert_eq!((name.as_str(), *target), ("inner", Some(stmts[13])));
    let StmtKind::Assign { lhs, rhs, .. } = &stmt(&found, stmts[21]).kind else {
        panic!("an assignment");
    };
    let ExprKind::Select { base, select } = &expr(&found, *rhs).kind else {
        panic!("a select");
    };
    assert!(matches!(select, Select::Up { .. }));
    assert_eq!(refers(&found, *base), "r");
    let ExprKind::Select { base, select } = &expr(&found, *lhs).kind else {
        panic!("a select");
    };
    assert!(matches!(select, Select::Bit(_)));
    assert_eq!(refers(&found, *base), "mem");
    let StmtKind::Disable { target, .. } = &stmt(&found, stmts[26]).kind else {
        panic!("a disable");
    };
    assert_eq!(*target, Some(body));
    assert_eq!(
        found.design.object_path(object(&found, "top.mem")),
        "top.mem"
    );
    assert_eq!(
        found
            .design
            .r#type(found.design.object(object(&found, "top.mem")).ty)
            .to_string(),
        "logic [0:7]"
    );
}

#[test]
fn statements_with_attributes_keep_their_bodies() {
    let source = "\
module top;
  reg [3:0] r;
  reg a;
  initial begin
    (* k1 *) (* k2 = 1 *) a = 1;
    a = 0;
    if (a) (* k *) r = 1; else r = 2;
    case (a) 1'b0: (* k *) r = 3; default: r = 4; endcase
    while (a) (* k *) r = 5;
    for (r = 0; r < 2; r = r + 1) (* k *) a = 1;
    #1 (* k *) r = 6;
    (* k *) ;
    if (a) ;
  end
endmodule
";
    for found in [plain(source), systemverilog(source)] {
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let (_, body) = procedural(&found, "top", 0);
        let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
            panic!("expected an initial block");
        };
        let text: Vec<_> = stmts.iter().map(|id| found.design.stmt_text(*id)).collect();
        assert_eq!(
            text,
            [
                "a = 1;",
                "a = 0;",
                "if (a) r = 1; else r = 2;",
                "case (a) 1'd0: r = 3; default: r = 4; endcase",
                "while (a) r = 5;",
                "for (r = 0; r < 2; r = r + 1) a = 1;",
                "#1 r = 6;",
                ";",
                "if (a) ;",
            ]
        );
    }
}

#[test]
fn statements_with_unrecognized_syntax_are_reported() {
    for invalid in ["", "+;"] {
        let found = plain(&format!(
            "module top;\ninitial begin\n  (* k *) {invalid}\nend\nendmodule\n"
        ));
        assert!(found.has_errors());
        assert!(!found.design.is_complete());
        let diagnostic = found
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.section == Some(Section::Statements))
            .expect("a diagnostic for the unrecognized statement");
        let loc = diagnostic.loc.expect("a statement location");
        let position = found.design.position(loc).unwrap();
        assert_eq!((position.file.as_str(), position.line), ("top.v", 3));
        assert!(found.design.unread().contains(&loc));
        let (_, body) = procedural(&found, "top", 0);
        let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
            panic!("expected an initial block");
        };
        assert!(matches!(stmt(&found, stmts[0]).kind, StmtKind::Unsupported));
    }
}

// ---- literals ---------------------------------------------------------------

/// The bits of `value` in `width` bits, most significant first.
fn bits(width: u32, value: u128) -> String {
    format!("{value:0width$b}", width = width as usize)
}

#[test]
fn integer_literals_take_the_size_the_base_and_the_digits_give() {
    // The values are the ones Icarus Verilog 13.0 prints for the same
    // literals on 2026-12-16, and the ones Verilator 5.054 prints for
    // those whose bits are all known, except for the two plain decimals
    // past 31 bits. Those are 32 signed bits, their low 32 bits kept (IEEE
    // 1364-2005 §5.4.1, Table 5-22; see
    // `an_unsized_decimal_past_32_bits_gives_one_value_in_a_parameter_a_net_assignment_and_a_process_expression`).
    // Measured on 2026-12-20 with `reg [63:0] r, s;` assigned `2147483648`
    // and `8589934592` and printed with `$display("%0d %0d %0d %0d", r, s,
    // $bits(2147483648), $bits(8589934592))` as `lits.v`: Icarus Verilog
    // 13.0 prints `2147483648 8589934592 33 35` (`iverilog -g2005 -o
    // lits.out lits.v && vvp -n lits.out`), and Verilator 5.054 prints
    // `18446744071562067968 18446744065119617024 32 34`, which is
    // `-2147483648` and `-8589934592` in 64 signed bits (`verilator
    // --binary -Wno-fatal --top-module top lits.v --Mdir obj_lits &&
    // obj_lits/Vtop`). Neither reference reads `8589934592` as 0.
    let found = plain(concat!(
        "module top;\n",
        "  reg [63:0] r;\n",
        "  initial begin\n",
        "    r = 12'h0Fx1; r = 'hFF; r = 9'sd3; r = 4'shf; r = 2147483648;\n",
        "    r = 8589934592; r = 3'd9; r = 4'bx; r = 'b1; r = 4'bx1;\n",
        "    r = 4'bz1; r = 1_000; r = 64'hFFFFFFFFFFFFFFFF; r = 12'o7777;\n",
        "    r = 4'b?01?;\n",
        "  end\n",
        "endmodule\n",
    ));
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a block");
    };
    let values: Vec<(u32, String, bool)> = stmts
        .iter()
        .map(|id| match &stmt(&found, *id).kind {
            StmtKind::Assign { rhs, .. } => integer(&found, *rhs),
            kind => panic!("{kind:?}"),
        })
        .collect();
    let all = |width: u32| "1".repeat(width as usize);
    assert_eq!(
        values,
        [
            (12, "1111xxxx0001".to_owned(), false),
            (32, bits(32, 255), false),
            (9, bits(9, 3), true),
            (4, bits(4, 15), true),
            (32, bits(32, 1 << 31), true),
            (32, bits(32, 0), true),
            (3, bits(3, 1), false),
            (4, "xxxx".to_owned(), false),
            (32, bits(32, 1), false),
            (4, "xxx1".to_owned(), false),
            (4, "zzz1".to_owned(), false),
            (32, bits(32, 1000), true),
            (64, all(64), false),
            (12, all(12), false),
            (4, "z01z".to_owned(), false),
        ]
    );
    let warnings = problems(&found, Severity::Warning);
    assert_eq!(warnings.len(), 2, "{warnings:#?}");
    assert!(warnings[0].starts_with("top.v:4:9: the literal"));
    assert!(
        warnings[1].starts_with("top.v:5:25: the literal"),
        "{warnings:#?}"
    );
    assert!(problems(&found, Severity::Error).is_empty());
}

/// An unsized decimal is 32 signed bits whatever its value, so one past 31
/// bits keeps its low 32 bits: IEEE 1364-2005 §5.4.1, Table 5-22, gives an
/// unsized constant number the bit length of an integer, and §2.5.1 reads a
/// simple decimal number as signed (IEEE 1800 §5.7.1). The lowering pass
/// reads the literal through the typing layer's reader, as the constant
/// evaluators do (#539), so a parameter, a net declaration assignment and a
/// process expression hold one width, sign and value.
///
/// The references disagree with each other and with this reading. Measured
/// on 2026-12-20 for the issue's program, the two declarations of the first
/// program below, with `$display("%0d %0d %0d %0d", P, Q, w, v);` in an
/// `initial` process as `dec.v`: Icarus Verilog 13.0 prints `2147483648
/// 4294967296 2147483648 4294967296` with `iverilog -g2005 -o dec.out dec.v
/// && vvp -n dec.out`, and Verilator 5.054 prints `18446744071562067968
/// 18446744069414584320 18446744071562067968 18446744069414584320`, which
/// is `-2147483648` and `-4294967296` in 64 signed bits, with `verilator
/// --binary -Wno-fatal --top-module top dec.v --Mdir obj_dec && obj_dec/Vtop`.
/// Each reads the literal the same way in a parameter and in a net;
/// `docs/elaboration-coverage.md` records the disagreement.
#[test]
fn an_unsized_decimal_past_32_bits_gives_one_value_in_a_parameter_a_net_assignment_and_a_process_expression(
) {
    use iapyx::typing::{Diagnostics, Evaluator, Sign};
    use iapyx_value::Vec4;

    let literal = |magnitude: u128| Const::Int {
        value: Vec4::parse(&bits(32, magnitude)).unwrap(),
        signed: true,
    };
    let [two_31, two_32] = [literal(1 << 31), literal(0)];
    let found = plain(concat!(
        "module top;\n",
        "  localparam [63:0] P = 2147483648, Q = 4294967296;\n",
        "  localparam U = 2147483648, V = 4294967296;\n",
        "  wire [63:0] w = 2147483648, v = 4294967296;\n",
        "  reg [63:0] r;\n",
        "  initial begin r = 2147483648; r = 4294967296; end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let constant = |id: ExprId| match &expr(&found, id).kind {
        Const(constant) => constant.clone(),
        kind => panic!("`{kind:?}` is not a constant"),
    };
    // The literal in a net declaration assignment.
    let nets: Vec<(String, Const)> = assigns(&found, "top")
        .into_iter()
        .map(|(lhs, rhs)| (refers(&found, lhs), constant(rhs)))
        .collect();
    assert_eq!(
        nets,
        [
            ("w".to_owned(), two_31.clone()),
            ("v".to_owned(), two_32.clone()),
        ]
    );
    // The same literal in a process expression.
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a block");
    };
    let process: Vec<Const> = stmts
        .iter()
        .map(|id| match &stmt(&found, *id).kind {
            StmtKind::Assign { rhs, .. } => constant(*rhs),
            kind => panic!("{kind:?}"),
        })
        .collect();
    assert_eq!(process, [two_31.clone(), two_32.clone()]);
    // `P == w` and `Q == v`: the parameter holds the net's literal extended
    // to the net's 64 bits by the literal's own sign (IEEE 1364-2005 §5.4).
    for (name, net) in [("P", &two_31), ("Q", &two_32)] {
        let Const::Int { value, .. } = net else {
            unreachable!()
        };
        let driven = Const::Int {
            value: value.resized(64, Sign::Signed),
            signed: false,
        };
        assert_eq!(
            top_parameter(&found, name),
            Some(driven),
            "{name} == {net:?}"
        );
    }
    // A parameter of no written type holds the literal as the lowering pass
    // reads it, and so does the typing layer on its own.
    let declarations = "localparam U = 2147483648, V = 4294967296;";
    let scope = typing::scope_of(declarations);
    for (name, expression, held) in [("U", "2147483648", &two_31), ("V", "4294967296", &two_32)] {
        assert_eq!(top_parameter(&found, name), Some(held.clone()), "{name}");
        let node = typing::expr(expression);
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
        assert_eq!(
            evaluator.evaluate(&node, None),
            Some(typed_constant(held)),
            "`{expression}` as the typing layer reads it"
        );
        assert!(!diagnostics.has_errors(), "{diagnostics:?}");
    }
    // On both sides of the boundary, and at the top of the 32 bits.
    let boundary =
        plain("module m; wire [63:0] a = 2147483647, b = 2147483648, c = 4294967295; endmodule");
    assert!(boundary.diagnostics.is_empty(), "{}", boundary.render());
    let values: Vec<(u32, String, bool)> = assigns(&boundary, "m")
        .iter()
        .map(|(_, rhs)| integer(&boundary, *rhs))
        .collect();
    assert_eq!(
        values,
        [
            (32, bits(32, (1 << 31) - 1), true),
            (32, bits(32, 1 << 31), true),
            (32, bits(32, (1u128 << 32) - 1), true),
        ]
    );
}

/// The `%0d` a `$display` writes for a value elaboration holds.
fn displayed(constant: &Const) -> String {
    use iapyx::elab::Value as Plan;
    use iapyx_value::Sign;
    match constant {
        Const::Int { value, signed } => Plan::Int(
            value.clone(),
            if *signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            },
        )
        .format_decimal(),
        Const::Real(value) => Plan::Real(*value).format_decimal(),
        Const::Str(bytes) => Plan::Str(bytes.clone()).format_decimal(),
        other => panic!("a value a probe prints: {other:?}"),
    }
}

/// Whether a value is true where it stands as a condition (IEEE 1364-2005
/// §5.1.9): an unknown bit reads false.
fn is_true(constant: &Const) -> bool {
    match constant {
        Const::Int { value, .. } => value.truth() == Some(true),
        Const::Real(value) => *value != 0.0,
        Const::Str(bytes) => bytes.iter().any(|&byte| byte != 0),
        other => panic!("a value read as a condition: {other:?}"),
    }
}

/// The number, string and unbased literal family has one reader, the typing
/// layer's `Evaluator` over the scope a constant expression is written in
/// (#511, #513). A literal gives one value wherever elaboration reads a
/// constant expression: in a parameter's initializer, at the parameter's
/// declared width (`eval_with_width`) and with the state of its type for a
/// parameter of no written type (`eval_with_state`); in a range bound and a
/// `$display` probe (`eval`) and in a generate condition (`eval_condition`);
/// in the body of a constant function; and as the typing layer's parameter
/// of the same declaration.
#[test]
fn number_string_and_unbased_literals_give_one_value_in_each_place_a_constant_expression_is_read() {
    use iapyx::typing::{Binding, DataType, Diagnostics, Evaluator};
    use iapyx_value::Sign;

    let integral: &[&str] = &[
        "0",
        "1_000",
        "2147483647",
        "2147483648",
        "4294967296",
        "9999999999999999999999999",
        "'h1_0000_0000",
        "'d4294967295",
        "'d4294967296",
        "'d4_294_967_297",
        "'d8589934593",
        "'d18446744073709551615",
        "'sd4294967296",
        "32'd4294967296",
        "12'hA5C",
        "1_6'hABCD",
        "8'sd255",
        "4'bx1",
        "4'b?01?",
        "8'Oz",
        "7'sHXf",
        "'d?",
        "'0",
        "'1",
        "'x",
        "'z",
        "8'hFF + '1",
    ];
    let mut declarations = String::from("timeunit 1ns; timeprecision 1ps;\n");
    let mut processes = String::new();
    for (at, expression) in integral.iter().enumerate() {
        declarations.push_str(&format!(
            "  localparam [63:0] W{at} = {expression};\n  localparam U{at} = {expression};\n  \
             function automatic logic [63:0] f{at}(); f{at} = {expression}; endfunction\n  \
             localparam [63:0] F{at} = f{at}();\n"
        ));
        processes.push_str(&format!(
            "  if ({expression}) begin : c{at} initial $display(\"%m %0d\", {expression}); end\n  \
             else begin : n{at} initial $display(\"%m %0d\", {expression}); end\n  \
             initial $display(\"%m W{at}=%0d U{at}=%0d F{at}=%0d\", W{at}, U{at}, F{at});\n"
        ));
    }
    // 2^128 + 1. A based decimal keeps its written or inferred width
    // (§5.7.1), while a plain decimal keeps its low 32 bits (Table 5-22).
    let magnitude = "340282366920938463463374607431768211457";
    declarations.push_str(&format!(
        "  localparam WIDE = 129'd{magnitude}, UNSIZED = 'd{magnitude},\n\
         NARROW = 8'd{magnitude}, PLAIN = {magnitude};\n"
    ));
    declarations.push_str(concat!(
        // A string literal is the packed constant of its characters where an
        // integral value is read (IEEE 1364-2005 §2.6.1; IEEE 1800-2017
        // §5.9), and the string it writes where a string is (§6.16).
        "  localparam string S = \"a\\nb\\101\\x41\";\n",
        "  localparam string E = \"\";\n",
        "  localparam T = \"ab\";\n",
        "  localparam [23:0] STRING_DIRECT = \"A\\000B\";\n",
        "  function automatic logic [23:0] packed_literal(); packed_literal = \"A\\000B\"; endfunction\n",
        "  localparam [23:0] STRING_CALL = packed_literal();\n",
        "  localparam B = $bits(\"ab\"), BE = $bits(\"\"), BP = $bits((\"ab\")), C = $clog2(\"ab\");\n",
        "  localparam [7:0] K = 8'(\"ab\");\n",
        "  localparam string CS = string'(\"ab\");\n",
        "  localparam real R = real'(\"A\");\n",
        "  localparam string COND = 1 ? \"a\" : \"bcd\";\n",
        "  localparam [23:0] PACKED = 1 ? \"a\" : \"bcd\";\n",
        // An unbased literal is as wide as its context (IEEE 1800-2017 §5.7.1).
        "  localparam [63:0] ONES = '1, ZEROS = '0;\n",
        "  localparam signed [7:0] XS = 'x;\n",
        "  localparam [15:0] ZS = 'z;\n",
        "  localparam ONE = 'z, WB = $bits('1), SUM = 8'hFF + '1;\n",
        "  localparam [8'd3:0] RANGED = '1;\n",
        // The state of the type a parameter of no written type takes from
        // its value (IEEE 1800-2017 §6.20.2, §6.11.2): a number literal is
        // of a four-state type whatever its digits (§5.7), and an operator
        // over operands of two-state types is two-state.
        "  localparam TWO = 8'd1 + 8'd2; localparam HI = TWO[9];\n",
        "  localparam bit [3:0] BT = 4'b1010; localparam SUMB = BT + BT; localparam HB = SUMB[5];\n",
        "  localparam UNK = 8'bx1 + 8'd2; localparam UX = UNK[9];\n",
        "  localparam CAT = {8'd1, 8'd2}; localparam CX = CAT[20];\n",
        "  localparam LIT = 8'd5; localparam LX = LIT[9];\n",
        // A time literal is a real in the unit of the scale of time of its
        // module (IEEE 1800-2017 §5.8).
        "  localparam TM = 1.5ns; localparam time TI = 1.5ns; localparam real TR = 10ns;\n",
        "  function automatic real ft(); ft = 1.5ns; endfunction\n",
        "  localparam real TF = ft();\n",
    ));
    processes.push_str(concat!(
        "  wire [8'd3 + 8'd1 - 1:0] n = '1;\n",
        "  initial begin : blk reg [8'd3:0] r; r = '1; end\n",
        "  case (8'd3) 8'd2: begin : missed initial $display(\"%m\"); end\n",
        "    8'd3: begin : hit initial $display(\"%m\"); end\n",
        "    default: begin : other initial $display(\"%m\"); end endcase\n",
        "  if (\"\") begin : empty initial $display(\"%m\"); end\n",
        "  else begin : no_empty initial $display(\"%m\"); end\n",
        "  if (\"a\\x00b\") begin : nul initial $display(\"%m\"); end\n",
        "  else begin : no_nul initial $display(\"%m\"); end\n",
        "  if (2.5) begin : real_yes initial $display(\"%m\"); end\n",
        "  if (0.004ps) begin : sub_precision initial $display(\"%m\"); end\n",
        "  else begin : no_sub_precision initial $display(\"%m\"); end\n",
    ));
    let source = format!("module top;\n{declarations}{processes}endmodule\n");
    let found = systemverilog(&source);
    assert!(
        problems(&found, Severity::Error).is_empty(),
        "{}",
        found.render()
    );
    let parameter = |name: &str| {
        top_parameter(&found, name)
            .unwrap_or_else(|| panic!("top.{name} holds no value: {}", found.render()))
    };
    let int = |constant: &Const| match constant {
        Const::Int { value, signed } => (value.width(), value.clone(), *signed),
        other => panic!("{other:?} is not an integer"),
    };
    let scope = typing::scope_of_sv(&declarations);
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(&source),
    )];
    // The `$display` probes of a finished plan, which read the literal where
    // it stands and from each parameter.
    let lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    for (at, expression) in integral.iter().enumerate() {
        let name = |prefix: &str| format!("{prefix}{at}");
        // Parameter use and constant-function use of the literal give one value.
        assert_eq!(
            typed_constant(&parameter(&name("W"))),
            typed_constant(&parameter(&name("F"))),
            "`{expression}`: a parameter and a constant function"
        );
        // So does the typing layer's parameter of each declaration.
        for prefix in ["W", "U", "F"] {
            let Some(Binding::Value {
                value: Some(typed), ..
            }) = scope.get(&name(prefix))
            else {
                panic!("`{expression}`: `{prefix}{at}` names no value in the typing layer");
            };
            assert_eq!(
                typed_constant(&parameter(&name(prefix))),
                *typed,
                "`{expression}`: `{prefix}{at}` as the typing layer reads it"
            );
        }
        // And the typing layer, reading the literal on its own.
        let node = typing::expr_sv(expression);
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
        assert_eq!(
            evaluator.evaluate(&node, Some(&DataType::vector(64, Sign::Unsigned))),
            Some(typed_constant(&parameter(&name("W")))),
            "`{expression}` in 64 bits"
        );
        assert_eq!(
            evaluator.evaluate(&node, None),
            Some(typed_constant(&parameter(&name("U")))),
            "`{expression}` on its own"
        );
        assert!(
            !diagnostics.has_errors(),
            "`{expression}`: {:?}",
            diagnostics.messages()
        );
        // A generate condition reads the literal, and a `$display` probe
        // prints it where it stands and from each parameter.
        let [w, u, f] = [
            parameter(&name("W")),
            parameter(&name("U")),
            parameter(&name("F")),
        ];
        let branch = if is_true(&u) { "c" } else { "n" };
        let expected = [
            format!("top.{}{} {}", branch, at, displayed(&u)),
            format!(
                "top W{at}={} U{at}={} F{at}={}",
                displayed(&w),
                displayed(&u),
                displayed(&f)
            ),
        ];
        for line in expected {
            assert!(
                lines.contains(&line),
                "`{expression}`: no probe prints `{line}`: {lines:#?}"
            );
        }
    }

    // A string literal, packed and as a string; an unbased literal at the
    // width of its context; the state of an untyped parameter; a time literal.
    let unknown = |bit: &str, width: u32| Vec4::parse(&bit.repeat(width as usize)).unwrap();
    let wide = Const::Int {
        value: Vec4::from_value(129, &[1, 0, 1]),
        signed: false,
    };
    for (name, held) in [
        ("WIDE", wide.clone()),
        ("UNSIZED", wide),
        ("NARROW", Const::int(1, 8, false)),
        ("PLAIN", Const::int(1, 32, true)),
        ("S", Const::Str(b"a\nbAA".to_vec())),
        ("E", Const::Str(Vec::new())),
        (
            "T",
            Const::Int {
                value: Vec4::parse("0110000101100010").unwrap(),
                signed: false,
            },
        ),
        ("STRING_DIRECT", Const::int(0x41_00_42, 24, false)),
        ("STRING_CALL", Const::int(0x41_00_42, 24, false)),
        ("B", Const::int(16, 32, true)),
        ("BE", Const::int(8, 32, true)),
        ("BP", Const::int(16, 32, true)),
        ("C", Const::int(15, 32, true)),
        ("K", Const::int(0x62, 8, false)),
        ("CS", Const::Str(b"ab".to_vec())),
        ("R", Const::Real(65.0)),
        ("COND", Const::Str(b"a".to_vec())),
        ("PACKED", Const::int(0x61, 24, false)),
        ("ONES", Const::int(u64::MAX, 64, false)),
        ("ZEROS", Const::int(0, 64, false)),
        (
            "XS",
            Const::Int {
                value: unknown("x", 8),
                signed: true,
            },
        ),
        (
            "ZS",
            Const::Int {
                value: unknown("z", 16),
                signed: false,
            },
        ),
        (
            "ONE",
            Const::Int {
                value: unknown("z", 1),
                signed: false,
            },
        ),
        ("WB", Const::int(1, 32, true)),
        ("SUM", Const::int(0xFE, 8, false)),
        ("RANGED", Const::int(15, 4, false)),
        (
            "HI",
            Const::Int {
                value: unknown("x", 1),
                signed: false,
            },
        ),
        ("HB", Const::int(0, 1, false)),
        (
            "UX",
            Const::Int {
                value: unknown("x", 1),
                signed: false,
            },
        ),
        (
            "CX",
            Const::Int {
                value: unknown("x", 1),
                signed: false,
            },
        ),
        (
            "LX",
            Const::Int {
                value: unknown("x", 1),
                signed: false,
            },
        ),
        ("TM", Const::Real(1.5)),
        ("TR", Const::Real(10.0)),
        ("TF", Const::Real(1.5)),
    ] {
        assert_eq!(parameter(name), held, "top.{name}");
        let Some(Binding::Value {
            value: Some(typed), ..
        }) = scope.get(name)
        else {
            panic!("`{name}` names no value in the typing layer");
        };
        assert_eq!(
            typed_constant(&held),
            *typed,
            "`{name}` as the typing layer reads it"
        );
    }
    let (width, value, _) = int(&parameter("TI"));
    assert_eq!((width, value.to_u128()), (64, Some(2)));
    // A parameter of no written type takes a two-state type from an operator
    // over operands of two-state types, and a four-state type from a
    // number literal, bare, in an operator or in a concatenation (IEEE
    // 1800-2017 §5.7, §6.11.2).
    for (name, two_state) in [
        ("SUMB", true),
        ("TWO", false),
        ("UNK", false),
        ("CAT", false),
        ("LIT", false),
    ] {
        let ty = scope.get(name).unwrap().ty().unwrap();
        assert_eq!(ty.is_two_state(), two_state, "`{name}` in the typing layer");
    }
    let mut diagnostics = Diagnostics::new();
    let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
    for (expression, target, held) in [
        ("\"ab\"", None, typed_constant(&parameter("T"))),
        (
            "\"ab\"",
            Some(DataType::String),
            typed_constant(&parameter("CS")),
        ),
        (
            "\"\"",
            Some(DataType::String),
            typed_constant(&parameter("E")),
        ),
        ("1ns", None, iapyx::typing::Value::Real(1.0)),
        ("1.5ns", None, typed_constant(&parameter("TM"))),
    ] {
        let node = typing::expr_sv(expression);
        assert_eq!(
            evaluator.evaluate(&node, target.as_ref()),
            Some(held),
            "`{expression}` on its own in the typing layer"
        );
    }
    // A range bound of a declaration, read by the lowering pass.
    for path in ["top.n", "top.blk.r"] {
        let ty = found
            .design
            .r#type(found.design.object(object(&found, path)).ty);
        assert_eq!(ty.packed, [Dim::new(3, 0)], "{path}");
    }
    // A literal as a case selector and as a generate condition: of a string,
    // a real, a time literal below the precision and an unbased literal.
    for path in [
        "top.hit",
        "top.no_empty",
        "top.nul",
        "top.real_yes",
        "top.no_sub_precision",
    ] {
        assert!(
            lines.contains(&path.to_string()),
            "no probe prints `{path}`: {lines:#?}"
        );
    }
    for path in [
        "top.missed",
        "top.other",
        "top.empty",
        "top.no_nul",
        "top.sub_precision",
    ] {
        assert!(
            !lines.contains(&path.to_string()),
            "a probe prints `{path}`: {lines:#?}"
        );
    }
}

/// A literal that cannot be read is an error of the design where it stands,
/// in the words of the typing layer's evaluator, the one reader of a
/// literal: a based number of zero bits or wider than any value (IEEE
/// 1364-2005 §2.5.1; IEEE 1800-2017 §5.7.1), in an untaken arm too, and an
/// escape neither standard defines, once an occurrence (§2.6.1; §5.9.2).
/// A based number with a digit that is not one of its base is
/// `elab::plan::tests::a_based_number_with_a_digit_not_of_its_base_is_reported`.
#[test]
fn a_malformed_literal_is_reported_where_it_is_written_in_a_constant_expression() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam Z = 0'd1;\n",
        "  localparam W = 1_048_577'd1;\n",
        "  localparam S = \"\\q\\q\";\n",
        "  localparam D = 1 ? 0 : 0_0'd2;\n",
        "  localparam O = 4_294_967_296'd1;\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:2:18: a number may not be zero bits wide",
            "top.sv:3:18: a number may not be 1048577 bits wide: the widest is 1048576",
            "top.sv:4:19: unknown escape sequence `\\q`",
            "top.sv:4:21: unknown escape sequence `\\q`",
            "top.sv:5:26: a number may not be zero bits wide",
            "top.sv:6:18: `4_294_967_296` is not a number size",
        ]
    );
    assert!(
        !found.unsupported().any(|_| true),
        "a malformed literal is an error of the design: {}",
        found.render()
    );
    for name in ["Z", "W", "D", "O"] {
        assert_eq!(top_parameter(&found, name), None, "top.{name}");
    }
    // An escape neither standard defines holds the character after the
    // backslash, as Icarus Verilog 13.0 holds it (§2.6.1; §5.9.2).
    assert_eq!(
        top_parameter(&found, "S"),
        Some(Const::int(0x7171, 16, false))
    );
}

#[test]
fn invalid_literal_sizes_report_errors_and_recover_at_the_width_limits() {
    let found = plain("module m; wire a = 0'b1, b = 1048577'h1; endmodule");
    let errors: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && d.code == Code::Literal)
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        errors,
        [
            "an integer literal has size zero",
            "an integer literal of more than 1048576 bits",
        ]
    );
    let widths: Vec<_> = assigns(&found, "m")
        .into_iter()
        .map(|(_, rhs)| match &expr(&found, rhs).kind {
            Const(Const::Int { value, .. }) => value.width(),
            kind => panic!("expected an integer, got {kind:?}"),
        })
        .collect();
    assert_eq!(widths, [0, 1_048_576]);
}

#[test]
fn real_string_and_time_literals_take_their_values() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  real x;\n",
        "  string s;\n",
        "  initial begin\n",
        "    x = 2.5e-2; x = 1e3; x = 1.5;\n",
        "    s = \"a\\nb\\101\\x41\";\n",
        "    #1ns; x = 2.1ms;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a block");
    };
    let reals: Vec<f64> = stmts[..3]
        .iter()
        .map(|id| match &stmt(&found, *id).kind {
            StmtKind::Assign { rhs, .. } => match &expr(&found, *rhs).kind {
                Const(Const::Real(value)) => *value,
                kind => panic!("{kind:?}"),
            },
            kind => panic!("{kind:?}"),
        })
        .collect();
    assert_eq!(reals, [0.025, 1000.0, 1.5]);
    assert_eq!(
        match &expr(&found, rhs_of(&found, stmts[3])).kind {
            Const(Const::Str(bytes)) => bytes.clone(),
            kind => panic!("{kind:?}"),
        },
        b"a\nbAA".to_vec()
    );
    let StmtKind::Delay { delay, .. } = &stmt(&found, stmts[4]).kind else {
        panic!("a delay");
    };
    assert!(matches!(
        &expr(&found, delay.values[0]).kind,
        Const(Const::Time {
            value: 1.0,
            unit: TimeUnit::Ns
        })
    ));
    assert!(matches!(
        &expr(&found, rhs_of(&found, stmts[5])).kind,
        Const(Const::Time {
            value: 2.1,
            unit: TimeUnit::Ms
        })
    ));
}

fn rhs_of(found: &Elaborated, id: StmtId) -> ExprId {
    match &stmt(found, id).kind {
        StmtKind::Assign { rhs, .. } => *rhs,
        kind => panic!("{kind:?}"),
    }
}

#[test]
fn an_escape_sequence_the_standard_does_not_define_is_reported() {
    let found = plain(concat!(
        "module top;\n",
        "  reg [63:0] r;\n",
        "  initial r = \"a\\qb\";\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        ["top.v:3:17: unknown escape sequence `\\q`".to_owned()]
    );
    // The backslash is dropped, as Icarus Verilog 13.0 drops it.
    let (_, body) = procedural(&found, "top", 0);
    assert!(matches!(
        &expr(&found, rhs_of(&found, body)).kind,
        Const(Const::Str(bytes)) if *bytes == b"aqb".to_vec()
    ));
    assert_eq!(lines(&found).len(), 1);
}

#[test]
fn decimal_probes_preserve_the_packed_bytes_of_string_literals() {
    let program = r#"module top;
        localparam A = "A\000B";
        initial $display("%m literal=%0d parens=%0d parameter=%0d", "A\000B", ("A\000B"), A);
    endmodule"#;
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        block_probe(program).unwrap(),
        ["top literal=4259906 parens=4259906 parameter=4259906"]
    );
}

#[test]
fn display_probes_report_undefined_escapes_in_formats_and_arguments() {
    for arguments in [r#""%m\q""#, r#""%m %0d", "\q""#, r#""%m %0d", ("\q")"#] {
        let program = format!("module top; initial $display({arguments}); endmodule");
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&program),
        )];
        assert_eq!(
            iapyx::elab::probe::lines(files, Some("top")).unwrap_err(),
            "unknown escape sequence `\\q`",
            "{arguments}"
        );
    }
}

#[test]
fn display_probes_report_each_parameter_escape_once_across_instances() {
    let program = concat!(
        "module leaf; localparam S = \"\\q\\q\"; endmodule\n",
        "module top; leaf a(); leaf b(); endmodule\n",
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    let errors = iapyx::elab::probe::lines(files, Some("top")).unwrap_err();
    assert_eq!(
        errors.lines().collect::<Vec<_>>(),
        [
            "top.sv:1:30: error: unknown escape sequence `\\q`",
            "top.sv:1:32: error: unknown escape sequence `\\q`",
        ]
    );
}

#[test]
fn an_undefined_escape_is_reported_once_per_occurrence_in_an_expression() {
    // `\d` and `\x` with no digit are in neither table (IEEE 1364-2005
    // §2.6.1; IEEE 1800-2017 §5.9.2): one report per occurrence, at its
    // backslash, and the character after the backslash is what is held.
    let found = plain(concat!(
        "module top;\n",
        "  reg [63:0] r;\n",
        "  reg [7:0] s;\n",
        "  initial begin r = \"a\\d\\db\"; s = \"\\x\"; end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:4:23: unknown escape sequence `\\d`".to_owned(),
            "top.v:4:25: unknown escape sequence `\\d`".to_owned(),
            "top.v:4:36: unknown escape sequence `\\x`".to_owned(),
        ]
    );
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a block");
    };
    for (id, held) in [stmts[0], stmts[1]]
        .into_iter()
        .zip([b"addb".to_vec(), b"x".to_vec()])
    {
        assert!(matches!(
            &expr(&found, rhs_of(&found, id)).kind,
            Const(Const::Str(bytes)) if *bytes == held
        ));
    }
}

#[test]
fn typed_constant_expressions_report_each_undefined_escape_and_keep_their_values() {
    let source = r#"module top;
  wire x;
  function automatic integer identity(input integer a);
    identity = a;
  endfunction
  localparam W = $bits({x, "\q"});
  localparam P = identity("\q");
endmodule"#;
    let found = systemverilog(source);
    assert_eq!(top_parameter(&found, "W"), Some(Const::int(9, 32, true)));
    assert_eq!(top_parameter(&found, "P"), Some(Const::int(113, 32, true)));
    assert!(
        found.diagnostics.iter().all(|d| d.code == Code::Literal),
        "{}",
        found.render()
    );
    assert_eq!(
        lines(&found),
        [
            r#"top.sv:6:29: error: unknown escape sequence `\q`"#,
            r#"top.sv:7:28: error: unknown escape sequence `\q`"#,
        ]
    );
}

#[test]
fn a_width_query_and_a_declaration_report_shared_literal_escapes_once() {
    let found = systemverilog(
        r#"module top;
  function automatic int width(input int n);
    width = n + "\q";
  endfunction
  wire [width(0)+$bits("\q")-1:0] x;
  wire [$bits({x, "\q\q"})-1:0] y;
  localparam W = $bits(y);
endmodule"#,
    );
    assert_eq!(top_parameter(&found, "W"), Some(Const::int(137, 32, true)));
    assert!(
        found.diagnostics.iter().all(|d| d.code == Code::Literal),
        "{}",
        found.render()
    );
    assert_eq!(
        lines(&found),
        [
            r#"top.sv:3:18: error: unknown escape sequence `\q`"#,
            r#"top.sv:5:25: error: unknown escape sequence `\q`"#,
            r#"top.sv:6:20: error: unknown escape sequence `\q`"#,
            r#"top.sv:6:22: error: unknown escape sequence `\q`"#,
        ]
    );
}

#[test]
fn a_string_parameter_keeps_each_byte_of_its_literal() {
    // `\377` and `\xff` are each the one byte 0xFF (IEEE 1364-2005 §2.6.1;
    // IEEE 1800-2017 §5.9.2), in a parameter's value as in a literal: the
    // plan's bytes reach the design's constant whole.
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam string S = \"\\xff\";\n",
        "  localparam T = \"\\377\";\n",
        "  localparam U = \"\\400\";\n",
        "  localparam V = \"\\xff\\377\";\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    for (name, held) in [
        ("S", &[0xff][..]),
        ("T", &[0xff][..]),
        ("U", &[0x00][..]),
        ("V", &[0xff, 0xff][..]),
    ] {
        let parameter = found.design.object(object(&found, &format!("top.{name}")));
        // A `string` parameter holds the bytes; an untyped one is the packed
        // vector of eight bits a character the literal is (IEEE 1364-2005
        // §2.6.1).
        let ObjKind::Param {
            value: Some(value), ..
        } = &parameter.kind
        else {
            panic!(
                "`{name}` is not a parameter with a value: {:?}",
                parameter.kind
            );
        };
        let bytes = match value {
            Const::Str(bytes) => bytes.clone(),
            Const::Int { value, .. } if value.width() % 8 == 0 => {
                let bits = value.to_u128().expect("a known value");
                let count = (value.width() / 8) as usize;
                bits.to_be_bytes()[16 - count..].to_vec()
            }
            other => panic!("`{name}` is neither a string nor a packed vector: {other:?}"),
        };
        assert_eq!(bytes, held, "{name}");
    }
}

// ---- where a design came from -----------------------------------------------

#[test]
fn a_location_resolves_through_an_include_and_a_macro_expansion() {
    let found = preprocessed(
        &[
            (
                "defs.vh",
                "`define COUNTER reg [7:0] count; assign tick = count[0];\n",
            ),
            (
                "top.v",
                concat!(
                    "`include \"defs.vh\"\n",
                    "`timescale 1ns / 10ps\n",
                    "module top;\n",
                    "  `COUNTER\n",
                    "  wire w;\n",
                    "  assign w = count;\n",
                    "endmodule\n",
                ),
            ),
        ],
        &["top.v"],
    );
    assert!(!found.has_errors(), "{}", found.render());
    assert!(found.design.is_complete());
    let design = &found.design;
    assert_eq!(design.sources().len(), 1);
    assert_eq!(
        design.sources().unit(0).map(SourceUnit::name),
        Some("top.v")
    );

    let count = design.object(object(&found, "top.count"));
    let place = design.place(count.loc).expect("count has a place");
    assert_eq!(place.position.to_string(), "defs.vh:1:27");
    assert_eq!(
        place.line,
        "`define COUNTER reg [7:0] count; assign tick = count[0];"
    );
    assert_eq!(place.expansions.len(), 1);
    assert_eq!(place.expansions[0].name, "COUNTER");
    assert_eq!(place.expansions[0].use_site.to_string(), "top.v:4:3");
    assert_eq!(place.expansions[0].definition.to_string(), "defs.vh:1:9");

    let w = design.object(object(&found, "top.w"));
    let place = design.place(w.loc).expect("w has a place");
    assert_eq!(place.position.to_string(), "top.v:5:8");
    assert!(place.expansions.is_empty());
    assert_eq!(place.line, "  wire w;");
    assert_eq!(design.sources().text(w.loc), Some("w"));
    assert_eq!(
        design
            .place(design.instance(design.roots()[0]).loc)
            .map(|place| place.position.to_string()),
        Some("top.v:3:8".to_owned())
    );

    // The assignment the macro expansion wrote: its text sits in the
    // macro's definition, inside the expansion of its use.
    let assignments = assigns(&found, "top");
    assert_eq!(assignments.len(), 2);
    let (tick, rhs) = assignments[0];
    assert_eq!(refers(&found, tick), "tick");
    assert!(design.object(object(&found, "top.tick")).implicit);
    assert_eq!(
        design.sources().text(expr(&found, rhs).loc),
        Some("count[0]")
    );
    let place = design
        .place(expr(&found, rhs).loc)
        .expect("the assignment has a place");
    assert_eq!(place.position.to_string(), "defs.vh:1:48");
    assert_eq!(place.expansions[0].use_site.to_string(), "top.v:4:3");
    // The assignment written in the file itself.
    let (w, rhs) = assignments[1];
    assert_eq!(refers(&found, w), "w");
    let place = design
        .place(expr(&found, rhs).loc)
        .expect("the assignment has a place");
    assert_eq!(place.position.to_string(), "top.v:6:14");
    assert!(place.expansions.is_empty());
    let [top] = design.roots()[..] else {
        panic!("one top");
    };
    assert_eq!(
        design
            .instance(top)
            .time_scale
            .map(|scale| scale.to_string()),
        Some("1ns/10ps".to_owned())
    );
}

#[test]
fn a_diagnostic_inside_a_macro_expansion_names_the_use_and_the_definition() {
    let found = preprocessed(
        &[
            (
                "defs.vh",
                "`define LIMIT localparam L = $shortrealtobits(2);\n",
            ),
            (
                "top.v",
                "`include \"defs.vh\"\nmodule top;\n  `LIMIT\nendmodule\n",
            ),
        ],
        &["top.v"],
    );
    let diagnostics = lines(&found);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    assert!(diagnostics[0].starts_with("defs.vh:1:"));
    assert!(diagnostics[0].contains("the system function `$shortrealtobits`"));
    assert_eq!(
        diagnostics[1],
        "top.v:3:3: note: in this expansion of macro `LIMIT`"
    );
    assert_eq!(
        diagnostics[2],
        "defs.vh:1:9: note: macro `LIMIT` defined here"
    );
    assert_eq!(found.unsupported().collect::<Vec<_>>(), [Section::Typing]);
}

#[test]
fn timescale_and_default_nettype_apply_from_where_they_stand() {
    let found = plain(concat!(
        "`default_nettype wire\n",
        "module a; assign x = 1; endmodule\n",
        "`default_nettype none\n",
        "module b; assign y = 1; endmodule\n",
        "`default_nettype tri\n",
        "module c; assign z = 1; endmodule\n",
        "`timescale 1us / 1ns\n",
        "module d; wire w; endmodule\n",
        "`timescale 100ns\n",
        "module e; wire w; endmodule\n",
    ));
    let design = &found.design;
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:4:18: `y` is not declared, and `default_nettype none` forbids an implicit net"
                .to_owned()
        ]
    );
    for (path, net) in [("a.x", NetType::Wire), ("c.z", NetType::Tri)] {
        let x = design.object(object(&found, path));
        assert_eq!((&x.kind, x.implicit), (&ObjKind::Net(net), true), "{path}");
    }
    let scale = |path: &str| design.instance(instance(&found, path)).time_scale;
    for path in ["a", "b", "c"] {
        assert_eq!(scale(path), None, "{path}");
    }
    assert_eq!(
        scale("d").map(|scale| scale.to_string()),
        Some("1us/1ns".to_owned())
    );
    assert_eq!(
        scale("e").map(|scale| scale.to_string()),
        Some("100ns/100ns".to_owned())
    );
}

#[test]
fn timeunit_and_timeprecision_override_the_directive() {
    let found = systemverilog(concat!(
        "timeunit 1ns;\n",
        "timeprecision 1ps;\n",
        "module p; wire w; endmodule\n",
        "`timescale 10ns / 10ns\n",
        "module q; timeunit 1ps; wire w; endmodule\n",
        "module r; timeprecision 1fs; wire w; endmodule\n",
        "module s; wire w; endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    let design = &found.design;
    let scale = |path: &str| {
        design
            .instance(instance(&found, path))
            .time_scale
            .map(|scale| scale.to_string())
    };
    assert_eq!(scale("p"), Some("1ns/1ps".to_owned()));
    // The precision cannot be finer than... coarser than the unit: a
    // precision coarser than the unit reads as the unit.
    assert_eq!(scale("q"), Some("1ps/1ps".to_owned()));
    assert_eq!(scale("r"), Some("10ns/1fs".to_owned()));
    assert_eq!(scale("s"), Some("10ns/10ns".to_owned()));
}

// ---- what the kernel reads --------------------------------------------------

#[test]
fn a_consumer_reads_every_process_through_the_design_alone() {
    let found = plain(concat!(
        "module top(input clk, input [3:0] d, output reg [3:0] q, output wire y);\n",
        "  always @(posedge clk) q <= d;\n",
        "  assign y = &q;\n",
        "  and g(y, q[0], clk);\n",
        "  initial begin : init q = 4'd0; y = 1'b0; end\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    let design = &found.design;
    let top = design.roots()[0];
    // The objects each process touches, as a kernel lists them to build
    // its sensitivity: no syntax is read, only the design.
    let mut touched: Vec<Vec<iapyx::design::ObjectId>> = Vec::new();
    for process in design.processes_of(top) {
        let mut objects = Vec::new();
        match &design.process(process).kind {
            ProcessKind::Procedural { body, .. } => references(&found, *body, &mut objects),
            ProcessKind::Continuous { assigns, .. } => {
                for assign in assigns.iter() {
                    expression(&found, assign.lhs, &mut objects);
                    expression(&found, assign.rhs, &mut objects);
                }
            }
            ProcessKind::Gate { instance, .. } => {
                for connection in design.instance(*instance).connections.iter() {
                    if let Some(expr) = connection.expr {
                        expression(&found, expr, &mut objects);
                    }
                }
            }
        }
        touched.push(objects);
    }
    let names: Vec<Vec<String>> = touched
        .iter()
        .map(|objects| {
            objects
                .iter()
                .map(|object| design.object(*object).name.clone())
                .collect()
        })
        .collect();
    let list = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names,
        [
            list(&["clk", "q", "d"]),
            list(&["y", "q"]),
            list(&["y", "q", "clk"]),
            list(&["q", "y"])
        ]
    );
    let gate = design.children(top)[0];
    assert_eq!(
        design.def(design.instance(gate).def).kind,
        iapyx::design::DefKind::Gate(GateKind::And)
    );
    assert_eq!(design.instance(gate).name, "g");
    assert_eq!(design.instance(gate).connections.len(), 3);
    assert_eq!(design.instance(gate).connections[0].port, Some(0));
}

// ---- what is reported -------------------------------------------------------

fn has(errors: &[String], needle: &str) -> bool {
    errors.iter().any(|error| error.contains(needle))
}

#[test]
fn ports_of_a_header_of_names_agree_with_their_declarations() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-16. Verilator 5.054
    // accepts the two an input port declares as a variable as well.
    let agreed = [
        (
            "module m(a); wire [3:0] a; input [3:0] a; endmodule",
            "wire logic [3:0] input",
        ),
        (
            "module m(a); input a; wire a; endmodule",
            "wire logic input",
        ),
        (
            "module m(a); output a; reg a; endmodule",
            "var logic output",
        ),
        ("module m(a); input a; tri a; endmodule", "tri logic input"),
        ("module m(a, b); input a, b; endmodule", "wire logic input"),
    ];
    for (text, wanted) in agreed {
        let found = plain(text);
        assert!(!found.has_errors(), "{text}: {}", found.render());
        let a = found.design.object(object(&found, "m.a"));
        assert_eq!(
            format!(
                "{} {} {}",
                match &a.kind {
                    ObjKind::Net(net) => net.to_string(),
                    ObjKind::Var => "var".to_owned(),
                    kind => panic!("{kind:?}"),
                },
                found.design.r#type(a.ty),
                a.port.map_or_else(String::new, |port| port.to_string())
            ),
            wanted,
            "{text}"
        );
    }
    let disagreed = [
        ("module m(a); input a; reg a; endmodule", "top.v:1:27: the input port `a` is also declared as a variable"),
        ("module m(a); input a; integer a; endmodule", "top.v:1:31: the input port `a` is also declared as a variable"),
        ("module m(a); input a; wire [3:0] a; endmodule", "top.v:1:34: the port `a` has a range in its net or variable declaration and none in its input declaration"),
        ("module m(a); input [3:0] a; wire a; endmodule", "top.v:1:34: the port `a` has a range in its input declaration and none in its net or variable declaration"),
        ("module m(a); input a; output a; endmodule", "top.v:1:30: `a` is declared twice as a port"),
        ("module m(a); input a, a; endmodule", "top.v:1:23: `a` is declared twice as a port"),
        ("module m(a); input [3:0] a; wire [7:0] a; endmodule", "top.v:1:40: the port `a` is declared as `logic [3:0]` and as `logic [7:0]`"),
        ("module m(a); reg a; endmodule", "top.v:1:18: the port `a` has no input, output or inout declaration"),
        ("module m(a); endmodule", "top.v:1:10: the port `a` has no input, output or inout declaration"),
        ("module m(input [3:0] a); wire [3:0] a; endmodule", "top.v:1:37: `a` is declared twice in one scope"),
        ("module m(a); input c; endmodule", "top.v:1:20: `c` is not in the port list of the module"),
        ("module m(a); output [3:0] q; endmodule", "top.v:1:27: `q` is not in the port list of the module"),
        ("module m(a); output reg a; wire a; endmodule", "top.v:1:33: the output port `a` is also declared as a net"),
        ("module m(a); input wire a; tri a; endmodule", "top.v:1:32: the port `a` is declared as a `wire` net and as a `tri` net"),
    ];
    for (text, wanted) in disagreed {
        let found = plain(text);
        let errors = problems(&found, Severity::Error);
        assert!(
            errors.iter().any(|error| error == wanted),
            "{text}: wanted {wanted:?} in {errors:#?}"
        );
    }
    let twice = plain("module m(a); input a; output a; endmodule");
    assert_eq!(lines(&twice)[1], "top.v:1:20: note: it was declared here");
}

/// An output whose type is `integer` or `time`, declared in the body of a
/// module whose header lists names, declares an output variable of that type
/// (IEEE 1364-2005 §12.3.3; A.2.1.2 `output output_variable_type
/// list_of_variable_port_identifiers ;`, A.2.2.1 `output_variable_type ::=
/// integer | time`). Read as IEEE 1800, the declaration gives the same port.
/// Icarus Verilog 13.0 reads it under `-g2005` on 2026-12-20, and refuses a
/// range or a signing before the type, and an `input` or an `inout` of that
/// type; the parser refuses each as well.
#[test]
fn an_output_of_an_integer_or_a_time_type_declares_an_output_variable() {
    let source = concat!(
        "module leaf(y);\n",
        "  output integer y;\n",
        "endmodule\n",
        "module top; wire [3:0] z; leaf u(z); endmodule\n",
    );
    for found in [plain(source), systemverilog(source)] {
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let y = found.design.object(object(&found, "top.u.y"));
        assert_eq!((&y.kind, y.port), (&ObjKind::Var, Some(Direction::Output)));
        let ty = found.design.r#type(y.ty);
        assert_eq!(
            (ty.element, ty.to_string().as_str()),
            (Element::Integer, "integer")
        );
    }
    // A list of names, the two types, and `output reg`, each read alike in
    // the two languages.
    let source = concat!(
        "module m(y, t, a, b, q);\n",
        "  output integer y, a;\n",
        "  output time t, b;\n",
        "  output reg [3:0] q;\n",
        "endmodule\n",
    );
    for found in [plain(source), systemverilog(source)] {
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        for (name, kind, ty) in [
            ("y", ObjKind::Var, "integer"),
            ("a", ObjKind::Var, "integer"),
            ("t", ObjKind::Var, "time"),
            ("b", ObjKind::Var, "time"),
            ("q", ObjKind::Var, "logic [3:0]"),
        ] {
            let port = found.design.object(object(&found, &format!("m.{name}")));
            assert_eq!(
                (
                    &port.kind,
                    port.port,
                    found.design.r#type(port.ty).to_string()
                ),
                (&kind, Some(Direction::Output), ty.to_owned()),
                "{name}: {}",
                found.render()
            );
        }
    }
    // A net declared for the same port disagrees with the variable.
    let found = plain("module m(y); output integer y; wire y; endmodule");
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.v:1:37: the output port `y` is also declared as a net"]
    );
    // The standard gives the type to an `output` alone, with neither a
    // signing nor a range.
    for text in [
        "module m(y); input integer y; endmodule",
        "module m(y); input time y; endmodule",
        "module m(y); inout integer y; endmodule",
        "module m(y); output integer [3:0] y; endmodule",
        "module m(y); output signed integer y; endmodule",
        "module m(y); output time [3:0] y; endmodule",
    ] {
        let found = plain(text);
        assert!(found.has_errors(), "{text}: {}", found.render());
    }
}

#[test]
fn a_port_declaration_of_the_body_is_reported_once_per_module() {
    let found = plain(concat!(
        "module top; m a(); m b(); m c(); endmodule\n",
        "module m(x); wire x; endmodule\n",
    ));
    assert_eq!(problems(&found, Severity::Error).len(), 1);
}

#[test]
fn an_unread_location_is_recorded_once_for_a_repeated_module() {
    let found = plain(concat!(
        "module leaf; wire [1:0] w [2]; endmodule\n",
        "module top; leaf a(); leaf b(); endmodule\n",
    ));
    assert_eq!(found.unsupported().collect::<Vec<_>>(), [Section::Arrays]);
    assert_eq!(found.design.unread(), [found.diagnostics[0].loc.unwrap()]);
}

#[test]
fn connections_bind_by_order_by_name_and_implicitly() {
    let found = plain(concat!(
        "module top;\n",
        "  wire a, b, x, y;\n",
        "  s u1 (x, y);\n",
        "  s u2 (.a(x), .b(y));\n",
        "  s u3 (.a(x), .b());\n",
        "  s u4 (.a, .b);\n",
        "  s u5 (.b(y), .*);\n",
        "  s u6 (x);\n",
        "endmodule\n",
        "module s(input a, output b); endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    let design = &found.design;
    let ports = |path: &str| -> Vec<Option<String>> {
        design
            .instance(instance(&found, path))
            .connections
            .iter()
            .map(|connection| connection.expr.map(|expr| design.expr_text(expr)))
            .collect()
    };
    for path in ["top.u1", "top.u2"] {
        assert_eq!(
            ports(path),
            [Some("x".to_owned()), Some("y".to_owned())],
            "{path}"
        );
    }
    assert_eq!(ports("top.u3"), [Some("x".to_owned()), None]);
    assert_eq!(
        ports("top.u4"),
        [Some("a".to_owned()), Some("b".to_owned())]
    );
    assert_eq!(
        ports("top.u5"),
        [Some("a".to_owned()), Some("y".to_owned())]
    );
    assert_eq!(ports("top.u6"), [Some("x".to_owned()), None]);
    assert_eq!(
        design
            .instance(instance(&found, "top.u1"))
            .connections
            .iter()
            .map(|connection| connection.port)
            .collect::<Vec<_>>(),
        [Some(0), Some(1)]
    );
}

#[test]
fn ref_ports_bind_by_order_and_name() {
    let found = systemverilog(concat!(
        "module leaf(ref logic p); initial p = 1; endmodule\n",
        "module mid(ref logic q); leaf nested(q); endmodule\n",
        "module top; logic a, b; leaf u(a); leaf v(.p(b)); mid m(a); endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (path, actual) in [
        ("top.u", "top.a"),
        ("top.v", "top.b"),
        ("top.m.nested", "top.a"),
    ] {
        let port = object(&found, &format!("{path}.p"));
        let actual = object(&found, actual);
        let (_, body) = procedural(&found, path, 0);
        let StmtKind::Assign { lhs, .. } = found.design.stmt(body).kind else {
            panic!("expected an assignment in {path}");
        };
        let Ref(target) = found.design.expr(lhs).kind else {
            panic!("expected a variable target")
        };
        assert_eq!(target, port);
        assert_eq!(found.design.variable_storage(target), Some(actual));
        assert_eq!(found.design.variable_storage(actual), Some(actual));
    }
    assert_eq!(
        found.design.variable_storage(object(&found, "top.m.q")),
        Some(object(&found, "top.a"))
    );
}

#[test]
fn ref_ports_reject_nets_and_non_equivalent_variables() {
    for (formal, declaration, connection, reason) in [
        ("logic p", "wire actual;", "actual", "variable"),
        ("logic p", "wire actual;", ".p(actual)", "variable"),
        ("logic p", "logic [1:0] actual;", "actual", "equivalent"),
        ("logic p", "logic [1:0] actual;", ".p(actual)", "equivalent"),
        ("event p", "event actual[2];", "actual", "equivalent"),
        ("event p[2]", "event actual;", ".p(actual)", "equivalent"),
        ("int p", "int unsigned actual;", "actual", "unsigned"),
        (
            "logic [1:0] p",
            "logic actual[1:0];",
            ".p(actual)",
            "unpacked",
        ),
    ] {
        let source = format!(
            "module leaf(ref {formal}); endmodule\nmodule top; {declaration}\n  leaf u({connection});\nendmodule"
        );
        let found = systemverilog(&source);
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{}", found.render())
        };
        assert_eq!(diagnostic.code, Code::Connection, "{}", found.render());
        assert!(diagnostic.message.contains(reason), "{}", found.render());
        let loc = diagnostic.loc.unwrap();
        assert_eq!(&source[loc.start as usize..loc.end as usize], "actual");
        assert_eq!(loc.start as usize, source.rfind("actual").unwrap());
        assert!(
            found.design.instance(instance(&found, "top.u")).connections[0]
                .expr
                .is_none()
        );
        assert_eq!(
            found.design.variable_storage(object(&found, "top.u.p")),
            None
        );
    }
}

#[test]
fn ref_ports_bind_equivalent_event_arrays() {
    let found = systemverilog(concat!(
        "module leaf(ref event p[2][3]); endmodule\n",
        "module top; event actual[1:0][3:5]; leaf u(.p(actual)); endmodule",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let actual = object(&found, "top.actual");
    let port = object(&found, "top.u.p");
    let design = &found.design;
    assert_eq!(design.r#type(design.object(actual).ty).elements(), Some(6));
    assert_eq!(design.variable_storage(port), Some(actual));
    let connection = &design.instance(instance(&found, "top.u")).connections[0];
    assert_eq!(design.expr(connection.expr.unwrap()).kind, Ref(actual));
}

#[test]
fn ref_ports_leave_unread_dimensions_unbound() {
    for (formal, declaration, code) in [
        ("logic p", "logic actual[]", Code::Unsupported),
        ("logic p[]", "logic actual", Code::Unsupported),
        ("logic p[$]", "logic actual", Code::Unsupported),
        ("logic p[int]", "logic actual", Code::Unsupported),
        ("logic p[2]", "logic actual[2][]", Code::Unsupported),
        ("logic p", "logic [MISSING:0] actual", Code::Range),
        ("logic [MISSING:0] p", "logic actual", Code::Range),
        ("logic p", "logic actual[MISSING:0]", Code::Range),
        ("logic p[MISSING:0]", "logic actual", Code::Range),
        ("logic p[0]", "logic actual", Code::Range),
        ("event p", "event actual[]", Code::Unsupported),
    ] {
        let found = systemverilog(&format!(
            "module leaf(ref {formal}); endmodule\nmodule top; {declaration}; leaf u(actual); endmodule"
        ));
        let design = &found.design;
        let port = object(&found, "top.u.p");
        let connection = &design.instance(instance(&found, "top.u")).connections[0];
        assert_eq!(
            found.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
            [code],
            "{}",
            found.render()
        );
        assert!(connection.expr.is_none(), "{formal} with {declaration}");
        assert_eq!(
            design.variable_storage(port),
            None,
            "{formal} with {declaration}"
        );
    }
}

#[test]
fn ref_ports_report_missing_and_selected_actuals() {
    let found = systemverilog(concat!(
        "module leaf(ref logic p); endmodule\n",
        "module top; logic a[1:0]; leaf missing(); leaf selected(a[0]); endmodule",
    ));
    let [missing, selected] = found.diagnostics.as_slice() else {
        panic!("{}", found.render())
    };
    assert_eq!(missing.code, Code::Connection);
    assert_eq!(selected.section, Some(Section::Ports));
    assert_eq!(selected.code, Code::Unsupported);
    for path in ["top.missing.p", "top.selected.p"] {
        assert_eq!(found.design.variable_storage(object(&found, path)), None);
    }
}

#[test]
fn ref_ports_compare_the_elaborated_types_of_each_instance() {
    let found = systemverilog(concat!(
        "module leaf #(parameter W=2) (p); ref logic [W-1:0] p [1:0]; endmodule\n",
        "module watch_event(ref event e); endmodule\n",
        "module top; logic [4:5] a [3:4]; bit [4:5] b [3:4]; logic signed [4:5] s [3:4];\n",
        "  event tick; watch_event watcher(tick);\n",
        "  logic [4:5] flat; leaf ok(a); leaf #(3) width(a); leaf states(b); leaf signing(s); leaf shape(flat); endmodule",
    ));
    let storage = |path| found.design.variable_storage(object(&found, path));
    assert_eq!(
        storage("top.watcher.e"),
        Some(object(&found, "top.tick")),
        "{}",
        found.render()
    );
    assert_eq!(
        storage("top.ok.p"),
        Some(object(&found, "top.a")),
        "{}",
        found.render()
    );
    for path in [
        "top.width.p",
        "top.states.p",
        "top.signing.p",
        "top.shape.p",
    ] {
        assert_eq!(storage(path), None, "{path}");
    }
    assert_eq!(found.diagnostics.len(), 4, "{}", found.render());
    assert!(
        found
            .diagnostics
            .iter()
            .all(|d| d.code == Code::Connection && d.message.contains("equivalent")),
        "{}",
        found.render()
    );
}

#[test]
fn a_connection_the_definition_cannot_take_is_reported() {
    let found = plain(concat!(
        "module top;\n",
        "  wire x, y;\n",
        "  s u6 (x, y, x);\n",
        "  s u7 (.c(x), .b(y));\n",
        "  s u8 (.a(x), .a(y), .b(y));\n",
        "  s u9 (.b(1'b0), .a(x));\n",
        "  bad u10 (x);\n",
        "  s ();\n",
        "endmodule\n",
        "module s(input a, output b); endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    for wanted in [
        "top.v:3:15: the instance has more connections than the module `s` has ports",
        "top.v:4:9: the module `s` has no port `c`",
        "top.v:5:16: the port `a` is connected twice",
        "top.v:6:12: `1'd0` cannot take the value of the port `b`",
        "top.v:7:3: the design defines no module `bad`",
        "top.v:8:5: an instance of `s` without a name",
    ] {
        assert!(has(&errors, wanted), "wanted {wanted:?} in {errors:#?}");
    }
    assert_eq!(errors.len(), 6, "{errors:#?}");
    assert!(found.design.is_complete());
}

#[test]
fn implicit_nets_are_declared_where_a_connection_or_an_assignment_needs_one() {
    let found = plain(concat!(
        "module top;\n",
        "  assign x = 1;\n",
        "  sub u (o, x);\n",
        "  assign q[3] = x;\n",
        "  initial r = x;\n",
        "endmodule\n",
        "module sub(input a, output b); endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    for wanted in [
        "top.v:4:10: nothing declares `q`",
        "top.v:5:11: nothing declares `r`",
    ] {
        assert!(has(&errors, wanted), "wanted {wanted:?} in {errors:#?}");
    }
    assert_eq!(errors.len(), 2, "{errors:#?}");
    let design = &found.design;
    assert_eq!(names(&found, "top"), ["x", "o"]);
    for path in ["top.x", "top.o"] {
        let implicit = design.object(object(&found, path));
        assert!(implicit.implicit, "{path}");
        assert_eq!(implicit.kind, ObjKind::Net(NetType::Wire));
        assert_eq!(design.r#type(implicit.ty).width(), Some(1));
        assert_eq!(implicit.port, None);
    }
}

#[test]
fn an_implicit_net_connects_to_the_port_it_was_declared_for() {
    let found = plain(concat!(
        "module top; wire i; sub u (o, i); assign i = 1; endmodule\n",
        "module sub(input a, output b); assign b = a; endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    let design = &found.design;
    let [a, b] = &design.instance(instance(&found, "top.u")).connections[..] else {
        panic!("two connections");
    };
    let (Some(a), Some(b)) = (a.expr, b.expr) else {
        panic!("both ports are connected");
    };
    assert_eq!(refers(&found, a), "o");
    assert_eq!(refers(&found, b), "i");
    assert!(design.object(object(&found, "top.o")).implicit);
    assert!(!design.object(object(&found, "top.i")).implicit);
}

// ---- gates, parameters and the instance tree -------------------------------

#[test]
fn gates_check_their_terminals_and_keep_their_delay_and_strength() {
    // What a gate with too few terminals does is Icarus Verilog 13.0's
    // verdict on 2026-12-16; Verilator 5.054 stops at the syntax.
    let found = plain(concat!(
        "module top;\n",
        "  wire y, a, b;\n",
        "  and g1 (y, a);\n",
        "  buf b2 (y, y, a);\n",
        "  not (strong0, weak1) #5 n1 (y, a, a);\n",
        "  pullup (y);\n",
        "  buf b1 (y);\n",
        "  bufif0 bf (y, a);\n",
        "  and g2 (1'b0, y);\n",
        "  buf b3[3:0] (y, a);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:7:7: the gate `buf` takes at least 2 terminals, and has 1".to_owned(),
            "top.v:8:10: the gate `bufif0` takes 3 terminals, and has 2".to_owned(),
            "top.v:9:11: `1'd0` cannot take the output of the gate".to_owned(),
        ]
    );
    let design = &found.design;
    let top = design.roots()[0];
    let gates: Vec<(String, iapyx::design::GateKind, String)> = design
        .children(top)
        .iter()
        .map(|child| {
            let instance = design.instance(*child);
            (
                design.instance_path(*child),
                match design.def(instance.def).kind {
                    iapyx::design::DefKind::Gate(kind) => kind,
                    kind => panic!("{kind:?}"),
                },
                instance.name.clone(),
            )
        })
        .collect();
    assert_eq!(
        gates,
        [
            ("top.g1".to_owned(), GateKind::And, "g1".to_owned()),
            ("top.b2".to_owned(), GateKind::Buf, "b2".to_owned()),
            ("top.n1".to_owned(), GateKind::Not, "n1".to_owned()),
            ("top.".to_owned(), GateKind::Pullup, String::new()),
            ("top.b1".to_owned(), GateKind::Buf, "b1".to_owned()),
            ("top.bf".to_owned(), GateKind::Bufif0, "bf".to_owned()),
            ("top.g2".to_owned(), GateKind::And, "g2".to_owned()),
            ("top.b3[0]".to_owned(), GateKind::Buf, "b3[0]".to_owned()),
            ("top.b3[1]".to_owned(), GateKind::Buf, "b3[1]".to_owned()),
            ("top.b3[2]".to_owned(), GateKind::Buf, "b3[2]".to_owned()),
            ("top.b3[3]".to_owned(), GateKind::Buf, "b3[3]".to_owned()),
        ]
    );
    let mut delays = Vec::new();
    for process in design.processes_of(top) {
        if let ProcessKind::Gate {
            instance,
            drive,
            delay,
        } = &design.process(process).kind
        {
            let delay = delay.as_ref().map(|delay| {
                delay
                    .values
                    .iter()
                    .map(|value| design.expr_text(*value))
                    .collect::<Vec<_>>()
            });
            delays.push((
                design.instance(*instance).name.clone(),
                drive.map(|drive| (drive.strength0, drive.strength1)),
                delay,
            ));
        }
    }
    let nothing = (String::new(), None, None);
    assert_eq!(
        delays,
        [
            ("g1".to_owned(), None, None),
            ("b2".to_owned(), None, None),
            (
                "n1".to_owned(),
                Some((Strength::Strong, Strength::Weak)),
                Some(vec!["5".to_owned()])
            ),
            nothing.clone(),
            ("b1".to_owned(), None, None),
            ("bf".to_owned(), None, None),
            ("g2".to_owned(), None, None),
            ("b3[0]".to_owned(), None, None),
            ("b3[1]".to_owned(), None, None),
            ("b3[2]".to_owned(), None, None),
            ("b3[3]".to_owned(), None, None),
        ]
    );
    // A scalar terminal is one bit, and every gate of the array takes it.
    for gate in &design.children(top)[7..] {
        assert_eq!(
            design
                .instance(*gate)
                .connections
                .iter()
                .map(|connection| connection.expr.map(|expr| design.expr_text(expr)))
                .collect::<Vec<_>>(),
            [Some("y".to_owned()), Some("a".to_owned())]
        );
    }
    assert_eq!(
        design
            .instance(design.children(top)[0])
            .connections
            .iter()
            .map(|connection| connection.expr.map(|expr| design.expr_text(expr)))
            .collect::<Vec<_>>(),
        [Some("y".to_owned()), Some("a".to_owned())]
    );
    assert!(design.find("top.n1").is_some());
    assert_eq!(design.instance_path(design.children(top)[3]), "top.");
}

/// What an instance connects to each of its ports, as Verilog writes it.
fn connected(found: &Elaborated, path: &str) -> Vec<String> {
    let design = &found.design;
    design
        .instance(instance(found, path))
        .connections
        .iter()
        .map(|connection| {
            connection
                .expr
                .map_or_else(|| "<unconnected>".to_owned(), |expr| design.expr_text(expr))
        })
        .collect()
}

/// The paths of the gates a process evaluates, in the order of the design.
fn gates(found: &Elaborated, path: &str) -> Vec<String> {
    let design = &found.design;
    design
        .processes_of(instance(found, path))
        .filter_map(|process| match &design.process(process).kind {
            ProcessKind::Gate { instance, .. } => Some(design.instance_path(*instance)),
            _ => None,
        })
        .collect()
}

#[test]
fn udp_array_terminals_are_reported_and_left_unbound() {
    let found = plain(concat!(
        "primitive pass_bit(y, a); output y; input a;\n",
        "  table 0 : 0; 1 : 1; endtable\n",
        "endprimitive\n",
        "module top; wire [1:0] y, a;\n",
        "  pass_bit u[1:0](y, a);\n",
        "  pass_bit scalar(y[0], a[0]);\n",
        "endmodule\n",
    ));
    let diagnostics: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.section == Some(Section::InstanceArrays))
        .collect();
    assert_eq!(diagnostics.len(), 1, "{}", found.render());
    let loc = diagnostics[0].loc.unwrap();
    assert_eq!(found.design.sources().text(loc), Some("[1:0]"));
    assert!(!found.design.is_complete());
    for path in ["top.u[1]", "top.u[0]"] {
        assert!(connected(&found, path).is_empty(), "{path}");
    }
    assert_eq!(connected(&found, "top.scalar"), ["y[0]", "a[0]"]);
}

#[test]
fn gate_arrays_reject_omitted_terminals() {
    let found = plain(concat!(
        "module top; wire [1:0] y, a;\n",
        "  and g[1:0](y, ,a);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.v:2:17: the gate `and` requires an expression for each terminal"]
    );
    assert!(!found.design.is_complete());
    assert_eq!(found.design.unread(), [found.diagnostics[0].loc.unwrap()]);
    assert_eq!(
        connected(&found, "top.g[0]"),
        ["y[0]", "<unconnected>", "a[0]"]
    );
    assert_eq!(
        connected(&found, "top.g[1]"),
        ["y[1]", "<unconnected>", "a[1]"]
    );
}

#[test]
fn gate_arrays_reject_named_terminals() {
    let found = plain(concat!(
        "module top; wire [1:0] y, a;\n",
        "  buf g[1:0](.y(y), .a(a));\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:2:14: the gate `buf` requires positional terminals",
            "top.v:2:21: the gate `buf` requires positional terminals",
        ]
    );
    assert!(!found.design.is_complete());
    for path in ["top.g[0]", "top.g[1]"] {
        assert_eq!(connected(&found, path), ["<unconnected>", "<unconnected>"]);
    }
}

#[test]
fn gate_arrays_bind_their_terminals_by_bit() {
    // A terminal of a gate array is one bit of an actual as wide as the
    // array, or a scalar every gate takes; the gate of the left bound as
    // written takes the most significant bit, whichever bound is the
    // larger and whichever way the actual is declared (IEEE 1364-2005
    // clause 7; IEEE 1800 §28.3.6). Icarus Verilog 13.0 and Verilator 5.054
    // read it so; `elaboration_differential.rs` pins what they print.
    let found = plain(concat!(
        "module top;\n",
        "  wire [3:0] y1, y2, y3, y5;\n",
        "  wire [0:3] y4;\n",
        "  wire [4:1] y6;\n",
        "  wire [1:0] y8;\n",
        "  reg [3:0] a, b;\n",
        "  reg en;\n",
        "  buf  b1[3:0] (y1, a);\n",
        "  and  a1[3:0] (y2, a, {b[0], b[1], b[2], b[3]});\n",
        "  not  n1[0:3] (y3, a);\n",
        "  buf  b2[0:3] (y4, a);\n",
        "  buf  b3[4:1] (y6, a[3:0]);\n",
        "  buf  b4[3:0] (y5, en);\n",
        "  buf  b5[1:0] (y8, 2'b10);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(connected(&found, "top.b1[3]"), ["y1[3]", "a[3]"]);
    assert_eq!(connected(&found, "top.b1[1]"), ["y1[1]", "a[1]"]);
    assert_eq!(connected(&found, "top.b1[0]"), ["y1[0]", "a[0]"]);
    assert_eq!(connected(&found, "top.a1[3]"), ["y2[3]", "a[3]", "b[0]"]);
    assert_eq!(connected(&found, "top.a1[0]"), ["y2[0]", "a[0]", "b[3]"]);
    // `n1[0]` is the left bound of `[0:3]`: it takes the most significant
    // bit of each descending vector. For ascending `y4`, that bit is `y4[0]`.
    assert_eq!(connected(&found, "top.n1[0]"), ["y3[3]", "a[3]"]);
    assert_eq!(connected(&found, "top.n1[3]"), ["y3[0]", "a[0]"]);
    assert_eq!(connected(&found, "top.b2[0]"), ["y4[0]", "a[3]"]);
    assert_eq!(connected(&found, "top.b2[3]"), ["y4[3]", "a[0]"]);
    assert_eq!(connected(&found, "top.b3[4]"), ["y6[4]", "a[3]"]);
    assert_eq!(connected(&found, "top.b3[2]"), ["y6[2]", "a[1]"]);
    assert_eq!(connected(&found, "top.b3[1]"), ["y6[1]", "a[0]"]);
    // A scalar is one bit: every gate takes it whole.
    for index in 0..4 {
        assert_eq!(
            connected(&found, &format!("top.b4[{index}]")),
            [&format!("y5[{index}]"), "en"]
        );
    }
    assert_eq!(connected(&found, "top.b5[1]"), ["y8[1]", "1'd1"]);
    assert_eq!(connected(&found, "top.b5[0]"), ["y8[0]", "1'd0"]);
    let mut paths = Vec::new();
    for index in 0..4 {
        for name in ["b1", "a1", "n1", "b2", "b4"] {
            paths.push(format!("top.{name}[{index}]"));
        }
    }
    paths.extend(["top.b3[4]", "top.b3[3]", "top.b3[2]", "top.b3[1]"].map(String::from));
    paths.extend(["top.b5[1]", "top.b5[0]"].map(String::from));
    let mut processes = gates(&found, "top");
    processes.sort();
    paths.sort();
    assert_eq!(processes, paths);
}

#[test]
fn instance_arrays_bind_their_ports_by_bit() {
    // A port of an instance array takes an actual as wide as the port, to
    // every element, or as wide as the port times the elements, split
    // between them from the left bound as written (IEEE 1364-2005 clause
    // 7, §12.1; IEEE 1800 §23.3.3). The width is the port's in each
    // instance, so an override reaches it.
    let top = concat!(
        "module top;\n",
        "  wire [3:0] a, y, u, v, w, t;\n",
        "  wire [7:0] z, s;\n",
        "  wire [1:0] two;\n",
        "  reg en;\n",
        "  leaf l[3:0] (two, a, y, z, en);\n",
        "  leaf2 m[0:3] (.a(a[3:0]), .y(u));\n",
        "  leaf2 n[4:1] (.a, .y(t));\n",
        "  leaf2 o[3:0] (.*);\n",
        "  wide #(2) p[1:0] (a, y);\n",
        "  wide #(4) q[0:0] (a, y);\n",
        "endmodule\n",
        "module leaf(input [1:0] b, input a, output y, output [1:0] z, input en);\n",
        "  assign y = a & en, z = {a, a};\n",
        "endmodule\n",
        "module leaf2(input a, output y); assign y = ~a; endmodule\n",
        "module wide #(parameter W = 1) (input [W - 1:0] i, output [W - 1:0] o);\n",
        "  assign o = ~i;\n",
        "endmodule\n",
    );
    let found = preprocessed(&[("top.v", top)], &["top.v"]);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(
        connected(&found, "top.l[3]"),
        ["two", "a[3]", "y[3]", "z[7:6]", "en"]
    );
    assert_eq!(
        connected(&found, "top.l[1]"),
        ["two", "a[1]", "y[1]", "z[3:2]", "en"]
    );
    assert_eq!(
        connected(&found, "top.l[0]"),
        ["two", "a[0]", "y[0]", "z[1:0]", "en"]
    );
    // The left bound as written takes the most significant bit.
    assert_eq!(connected(&found, "top.m[0]"), ["a[3]", "u[3]"]);
    assert_eq!(connected(&found, "top.m[3]"), ["a[0]", "u[0]"]);
    assert_eq!(connected(&found, "top.n[4]"), ["a[3]", "t[3]"]);
    assert_eq!(connected(&found, "top.n[1]"), ["a[0]", "t[0]"]);
    // `.name` and `.*` name the whole vector, split as a name does.
    assert_eq!(connected(&found, "top.o[3]"), ["a[3]", "y[3]"]);
    assert_eq!(connected(&found, "top.o[0]"), ["a[0]", "y[0]"]);
    // The width of the port is read in each instance.
    assert_eq!(connected(&found, "top.p[1]"), ["a[3:2]", "y[3:2]"]);
    assert_eq!(connected(&found, "top.p[0]"), ["a[1:0]", "y[1:0]"]);
    assert_eq!(connected(&found, "top.q[0]"), ["a", "y"]);
    // An array written as a size, `[2]`, is `[0:1]` (IEEE 1800 §7.4.2), and
    // binds as one does.
    let found = systemverilog(concat!(
        "module top; wire [1:0] a, y;\n",
        "  leaf u[2] (.a(a), .y(y)); buf b[2] (y, a);\n",
        "endmodule\n",
        "module leaf(input a, output y); assign y = ~a; endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(connected(&found, "top.u[1]"), ["a[0]", "y[0]"]);
    assert_eq!(connected(&found, "top.u[0]"), ["a[1]", "y[1]"]);
    assert_eq!(connected(&found, "top.b[1]"), ["y[0]", "a[0]"]);
    assert_eq!(connected(&found, "top.b[0]"), ["y[1]", "a[1]"]);
}

#[test]
fn instance_arrays_split_literals_in_declared_bit_order() {
    // A literal actual splits like a vector: the left element takes the
    // most significant bits (IEEE 1800 §23.3.3), and an unbased literal in a
    // concatenation, replication or select operand is one self-determined bit
    // (§5.7.1).
    let found = systemverilog(concat!(
        "module leaf(input [1:0] a); endmodule\n",
        "module bit1(input a); endmodule\n",
        "module top;\n",
        "  wire [3:0] x = 4'b1010;\n",
        "  leaf u[1:0](4'b1001);\n",
        "  leaf v[1:0]({2{2'b10}});\n",
        "  leaf w[1:0]({2'b10, 2'b01});\n",
        "  bit1 f[1:0]({'1, '0});\n",
        "  bit1 g[1:0]({2{'1}});\n",
        "  leaf h[1:0](x['1:'0]);\n",
        "  leaf i[1:0]({'1{2'b10}});\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(connected(&found, "top.u[1]"), ["2'd2"]);
    assert_eq!(connected(&found, "top.u[0]"), ["2'd1"]);
    assert_eq!(connected(&found, "top.v[1]"), ["2'd2"]);
    assert_eq!(connected(&found, "top.v[0]"), ["2'd2"]);
    assert_eq!(connected(&found, "top.w[1]"), ["2'd2"]);
    assert_eq!(connected(&found, "top.w[0]"), ["2'd1"]);
    assert_eq!(connected(&found, "top.f[1]"), ["1'd1"]);
    assert_eq!(connected(&found, "top.f[0]"), ["1'd0"]);
    assert_eq!(connected(&found, "top.g[1]"), ["1'd1"]);
    assert_eq!(connected(&found, "top.g[0]"), ["1'd1"]);
    // A select as wide as the port is whole to each element.
    assert_eq!(connected(&found, "top.h[1]"), ["x['1:'0]"]);
    assert_eq!(connected(&found, "top.h[0]"), ["x['1:'0]"]);
    assert_eq!(connected(&found, "top.i[0]"), ["{'1{2'd2}}"]);
    assert_eq!(connected(&found, "top.i[1]"), ["{'1{2'd2}}"]);
}

#[test]
fn instance_arrays_leave_mismatched_string_actuals_unconnected() {
    let found = plain(concat!(
        "module leaf(input a); endmodule\n",
        "module top; wire [3:0] y;\n",
        "  buf b[3:0](y, \"\");\n",
        "  leaf u[3:0](\"B\");\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 2, "{}", found.render());
    for (error, (location, literal)) in errors.iter().zip([("3:17", "\"\""), ("4:15", "\"B\"")]) {
        assert!(error.starts_with(&format!("top.v:{location}: ")), "{error}");
        assert!(error.contains(&format!("`{literal}` has 8")), "{error}");
    }
    for index in 0..4 {
        assert_eq!(
            connected(&found, &format!("top.b[{index}]")),
            [format!("y[{index}]"), "<unconnected>".to_owned()]
        );
        assert_eq!(
            connected(&found, &format!("top.u[{index}]")),
            ["<unconnected>"]
        );
    }
}

#[test]
fn instance_arrays_leave_driven_string_literals_unconnected() {
    let found = systemverilog(
        r#"
        module leaf(output [3:0] a); endmodule
        module top;
          wire x;
          leaf u[1:0]("A");
          buf b[7:0]("A", x);
        endmodule"#,
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 2, "{}", found.render());
    assert!(errors
        .iter()
        .any(|error| error.contains("cannot take the value of the port")));
    assert!(errors
        .iter()
        .any(|error| error.contains("cannot take the output of the gate")));
    for index in 0..2 {
        assert_eq!(
            connected(&found, &format!("top.u[{index}]")),
            ["<unconnected>"]
        );
    }
    for index in 0..8 {
        assert_eq!(
            connected(&found, &format!("top.b[{index}]")),
            ["<unconnected>", "x"]
        );
    }
}

#[test]
fn instance_arrays_leave_driven_localparam_connections_unconnected() {
    let found = systemverilog(concat!(
        "module leaf(output [7:0] P); endmodule\n",
        "module top; localparam [7:0] P = 8'h12; wire x;\n",
        "  leaf u[1:0]({\"A\", P});\n",
        "  buf b[15:0]({\"A\", P}, x);\n",
        "  leaf w[1:0](.*);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:3:21: `P` is a localparam and cannot be written",
            "top.sv:4:21: `P` is a localparam and cannot be written",
            "top.sv:5:15: `P` is a localparam and cannot be written",
        ],
    );
    for index in 0..2 {
        for module in ["u", "w"] {
            assert_eq!(
                connected(&found, &format!("top.{module}[{index}]")),
                ["<unconnected>"]
            );
        }
    }
    for index in 0..16 {
        assert_eq!(
            connected(&found, &format!("top.b[{index}]")),
            ["<unconnected>", "x"]
        );
    }
}

#[test]
fn gate_arrays_reject_a_literal_in_any_driven_terminal() {
    for gate in [
        "buf b[1:0](y, 2'b01, a);",
        "tran t[1:0](y, 2'b01);",
        "pullup p[1:0](2'b01);",
    ] {
        let found = systemverilog(&format!("module top; wire [1:0] y, a; {gate} endmodule\n"));
        assert!(!found.diagnostics.is_empty(), "{gate}: accepted");
        assert!(
            found.render().contains("cannot take the output"),
            "{gate}: {}",
            found.render()
        );
    }
}

#[test]
fn instance_arrays_preserve_the_direction_of_packed_slices() {
    let found = systemverilog(concat!(
        "module pair(input [1:0] a, output [1:0] y); assign y = a; endmodule\n",
        "module top;\n",
        "  wire [2:7] a, y, z, w;\n",
        "  wire [7:2] d;\n",
        "  pair u[1:0] (a[3:6], y[3:6]);\n",
        "  pair v[0:1] (a[3 +: 4], z[6 -: 4]);\n",
        "  pair x[1:0] (d[3 +: 4], w[3:6]);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (path, input, output) in [
        ("top.u[1]", "a[3:4]", "y[3:4]"),
        ("top.u[0]", "a[5:6]", "y[5:6]"),
        ("top.v[0]", "a[3:4]", "z[3:4]"),
        ("top.v[1]", "a[5:6]", "z[5:6]"),
        ("top.x[1]", "d[6:5]", "w[3:4]"),
        ("top.x[0]", "d[4:3]", "w[5:6]"),
    ] {
        assert_eq!(connected(&found, path), [input, output], "{path}");
    }
}

#[test]
fn instance_arrays_split_indexed_part_selects_with_variable_bases() {
    let found = plain(concat!(
        "module pair(input [1:0] a, b); endmodule\n",
        "module top;\n",
        "  wire [5:0] x; wire [0:5] y;\n",
        "  wire [1:0] z, w; reg [2:0] k;\n",
        "  pair u[1:0](x[k +: 4], y[k -: 4]);\n",
        "  pair whole[1:0](x[k +: 2], y[0:1]);\n",
        "  buf up[0:1](z, x[k +: 2]);\n",
        "  buf down[1:0](w, y[k -: 2]);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (path, terminals) in [
        ("top.u[1]", ["x[k +: 4][3:2]", "y[k -: 4][3:2]"]),
        ("top.u[0]", ["x[k +: 4][1:0]", "y[k -: 4][1:0]"]),
        ("top.whole[1]", ["x[k +: 2]", "y[0:1]"]),
        ("top.whole[0]", ["x[k +: 2]", "y[0:1]"]),
        ("top.up[0]", ["z[1]", "x[k +: 2][1]"]),
        ("top.up[1]", ["z[0]", "x[k +: 2][0]"]),
        ("top.down[1]", ["w[1]", "y[k -: 2][1]"]),
        ("top.down[0]", ["w[0]", "y[k -: 2][0]"]),
    ] {
        assert_eq!(connected(&found, path), terminals, "{path}");
    }
}

#[test]
fn instance_arrays_require_integral_input_selectors() {
    let found = plain(concat!(
        "module leaf(input a); endmodule\n",
        "module top(input [3:0] a, input [1:0] k, output wire [1:0] y, z, w);\n",
        "  real r; localparam real R = 1.5;\n",
        "  leaf literal[1:0](a[1.5]);\n",
        "  leaf variable[1:0](a[r]);\n",
        "  leaf arithmetic[1:0](a[k + R]);\n",
        "  leaf nested[1:0](a[k[r]]);\n",
        "  buf up[1:0](y, a[1.5 +: 2]);\n",
        "  buf down[1:0](z, a[r -: 2]);\n",
        "  leaf integral[1:0](a[k]);\n",
        "  leaf comparison[1:0](a[r > 0.0]);\n",
        "  buf good[1:0](w, a[k +: 2]);\n",
        "endmodule\n",
    ));
    let expected = ["1.5", "r", "k + R", "r", "1.5", "r"];
    assert_eq!(
        found.diagnostics.len(),
        expected.len(),
        "{}",
        found.render()
    );
    for (diagnostic, operand) in found.diagnostics.iter().zip(expected) {
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.code, Code::Connection);
        assert_eq!(
            found
                .design
                .sources()
                .text(diagnostic.loc.expect("index location")),
            Some(operand)
        );
        assert!(
            diagnostic.message.contains("integral index"),
            "{}",
            found.render()
        );
    }
    for i in 0..2 {
        for module in ["literal", "variable", "arithmetic", "nested"] {
            assert_eq!(
                connected(&found, &format!("top.{module}[{i}]")),
                ["<unconnected>"]
            );
        }
        assert_eq!(connected(&found, &format!("top.integral[{i}]")), ["a[k]"]);
        assert_eq!(
            connected(&found, &format!("top.comparison[{i}]")),
            ["a[r > 0.0]"]
        );
        for (gate, wire) in [("up", "y"), ("down", "z")] {
            assert_eq!(
                connected(&found, &format!("top.{gate}[{i}]")),
                [format!("{wire}[{i}]"), "<unconnected>".to_owned()]
            );
        }
        assert_eq!(
            connected(&found, &format!("top.good[{i}]")),
            [format!("w[{i}]"), format!("a[k +: 2][{i}]")]
        );
    }
}

#[test]
fn instance_arrays_leave_variable_destination_selects_unconnected() {
    let found = plain(concat!(
        "module leaf(output p, inout [1:0] io); endmodule\n",
        "module top(input [5:0] a, input [2:0] k, output wire [5:0] x, y, z);\n",
        "  localparam P = 2;\n",
        "  leaf u[1:0](.p(x[k +: 2]), .io(y[k -: 2]));\n",
        "  leaf v[1:0](.p(x[k]), .io({y[k], y[0]}));\n",
        "  buf g[1:0](z[P+1 +: 2], {x[k -: 1], x[0]}, a[k +: 2]);\n",
        "  buf h[1:0](z[P], {x[k], x[0]}, a[k]);\n",
        "endmodule\n",
    ));
    let expected = [
        ("x[k +: 2]", "constant base"),
        ("y[k -: 2]", "constant base"),
        ("x[k]", "constant index"),
        ("y[k]", "constant index"),
        ("x[k -: 1]", "constant base"),
        ("x[k]", "constant index"),
    ];
    assert_eq!(
        found.diagnostics.len(),
        expected.len(),
        "{}",
        found.render()
    );
    for (diagnostic, (select, message)) in found.diagnostics.iter().zip(expected) {
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.code, Code::Connection);
        assert_eq!(
            found
                .design
                .sources()
                .text(diagnostic.loc.expect("select location")),
            Some(select)
        );
        assert!(diagnostic.message.contains(message), "{}", found.render());
    }
    for i in 0..2 {
        for module in ["u", "v"] {
            assert_eq!(
                connected(&found, &format!("top.{module}[{i}]")),
                ["<unconnected>", "<unconnected>"]
            );
        }
        assert_eq!(
            connected(&found, &format!("top.g[{i}]")),
            [
                format!("z[{}]", 3 + i),
                "<unconnected>".to_owned(),
                format!("a[k +: 2][{i}]")
            ]
        );
        assert_eq!(
            connected(&found, &format!("top.h[{i}]")),
            ["z[P]", "<unconnected>", "a[k]"]
        );
    }
}

#[test]
fn instance_arrays_read_specparams_in_selects_and_replication_counts() {
    let found = plain(concat!(
        "module leaf(input a, output y); assign y = a; endmodule\n",
        "module top(input [3:0] a, output wire [3:0] x, y, z);\n",
        "  specparam [1:0] B = 1, N = 2;\n",
        "  buf g[1:0](x[B +: 2], a[B:0]);\n",
        "  buf h[1:0](y[B + 0 +: 2], a[0 +: N]);\n",
        "  leaf u[1:0]({N{a[0]}}, z[B +: 2]);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (path, terminals) in [
        ("top.g[1]", ["x[2]", "a[1]"]),
        ("top.g[0]", ["x[1]", "a[0]"]),
        ("top.h[1]", ["y[2]", "a[1]"]),
        ("top.h[0]", ["y[1]", "a[0]"]),
        ("top.u[1]", ["a[0]", "z[2]"]),
        ("top.u[0]", ["a[0]", "z[1]"]),
    ] {
        assert_eq!(connected(&found, path), terminals, "{path}");
    }
}

#[test]
fn instance_arrays_size_select_bounds_and_replication_counts_in_the_parent_scope() {
    let found = systemverilog(
        "module leaf(input a); endmodule
         module group #(parameter [1:0] N = 0) (input [7:0] x);
           leaf s[1:0](x[(N + 2'd1) +: 2]);
         endmodule
         module top;
           wire [7:0] x;
           wire [1:0] y;
           group #(3) wrap(x);
           group #(1) nowrap(x);
           leaf r[3:0]({(2'd3 + 2'd3){2'b10}});
           buf g[1:0](y, x[(2'sb11 + 3'd1) +: 2]);
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (path, bit) in [
        ("top.wrap.s[1]", "x[1]"),
        ("top.wrap.s[0]", "x[0]"),
        ("top.nowrap.s[1]", "x[3]"),
        ("top.nowrap.s[0]", "x[2]"),
        ("top.r[3]", "1'd1"),
        ("top.r[2]", "1'd0"),
        ("top.r[1]", "1'd1"),
        ("top.r[0]", "1'd0"),
    ] {
        assert_eq!(connected(&found, path), [bit], "{path}");
    }
    assert_eq!(connected(&found, "top.g[1]"), ["y[1]", "x[5]"]);
    assert_eq!(connected(&found, "top.g[0]"), ["y[0]", "x[4]"]);
}

#[test]
fn instance_arrays_leave_an_unpacked_formal_unconnected() {
    let found = systemverilog(
        "module leaf(input wire [1:0] a[0:1], input b); endmodule
         module top; wire [3:0] x; wire [1:0] y; leaf u[1:0](x, y); endmodule",
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 1, "{}", found.render());
    assert!(errors[0].contains("port `a`"), "{}", found.render());
    assert!(errors[0].contains("unpacked"), "{}", found.render());
    assert!(!found.design.is_complete());
    assert_eq!(connected(&found, "top.u[1]"), ["<unconnected>", "y[1]"]);
    assert_eq!(connected(&found, "top.u[0]"), ["<unconnected>", "y[0]"]);
}

#[test]
fn instance_arrays_distinguish_scalars_from_one_bit_vectors() {
    let found = systemverilog(
        "module leaf(input a); endmodule
         module top;
           wire x;
           wire [0:0] v;
           wire [1:0] y;
           leaf bad[1:0](x[0]);
           leaf nested[1:0](y[x[0]]);
           leaf good[1:0](v[0]);
           buf g[1:0](y, {x, v[0]});
         endmodule",
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 2, "{}", found.render());
    assert!(
        errors
            .iter()
            .all(|error| error.contains("cannot select from scalar `x`")),
        "{}",
        found.render()
    );
    for index in 0..2 {
        assert_eq!(
            connected(&found, &format!("top.bad[{index}]")),
            ["<unconnected>"]
        );
        assert_eq!(
            connected(&found, &format!("top.nested[{index}]")),
            ["<unconnected>"]
        );
        assert_eq!(connected(&found, &format!("top.good[{index}]")), ["v[0]"]);
    }
    assert_eq!(connected(&found, "top.g[1]"), ["y[1]", "x"]);
    assert_eq!(connected(&found, "top.g[0]"), ["y[0]", "v[0]"]);
}

#[test]
fn instance_arrays_select_a_one_bit_inferred_parameter() {
    let found = systemverilog(
        "module leaf(input a); endmodule
         module top;
           localparam A = 1'b1;
           localparam bit B = 1'b1;
           leaf good[1:0](A[0]);
           leaf bad[1:0](B[0]);
         endmodule",
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 1, "{}", found.render());
    assert!(
        errors[0].contains("cannot select from scalar `B`"),
        "{}",
        found.render()
    );
    for index in 0..2 {
        assert_eq!(connected(&found, &format!("top.good[{index}]")), ["A[0]"]);
    }
}

#[test]
fn instance_arrays_require_sized_operands_in_a_concatenation() {
    let found = systemverilog(
        "module leaf(input [31:0] a); endmodule
         module top;
           leaf bad[1:0]({1, 2});
           leaf rep[1:0]({2{1}});
           leaf grouped[1:0]({(1), ((2))});
           leaf rep_grouped[1:0]({2{(1)}});
           leaf rep_sized[1:0]({2{(32'd3)}});
           leaf good[1:0]({(32'd1), ((32'd2))});
         endmodule",
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 6, "{}", found.render());
    assert!(
        errors.iter().all(|error| error.contains("shall be sized")),
        "{}",
        found.render()
    );
    for index in 0..2 {
        assert_eq!(
            connected(&found, &format!("top.rep_sized[{index}]")),
            ["32'd3"]
        );
    }
    assert_eq!(connected(&found, "top.good[1]"), ["32'd1"]);
    assert_eq!(connected(&found, "top.good[0]"), ["32'd2"]);
}

#[test]
fn instance_arrays_report_selects_they_cannot_split() {
    let found = systemverilog(concat!(
        "module leaf(input a); endmodule\n",
        "module top;\n",
        "  reg [1:0] words[0:1];\n",
        "  logic [1:0][1:0] packed_words;\n",
        "  reg [3:0] a;\n",
        "  wire [2:0] y;\n",
        "  leaf word[1:0](words[0]);\n",
        "  leaf packed_word[1:0](packed_words[0]);\n",
        "  leaf outside[2:0](a[1:-1]);\n",
        "  leaf reversed[3:0](a[0:3]);\n",
        "  buf g[2:0](y, a[1 -: 3]);\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 5, "{}", found.render());
    for (error, actual) in errors.iter().zip([
        "words[0]",
        "packed_words[0]",
        "a[1:-1]",
        "a[0:3]",
        "a[1 -: 3]",
    ]) {
        assert!(
            error.contains(actual) && error.contains("not elaborated yet"),
            "{error}"
        );
    }
    assert!(!found.design.is_complete());
    for (name, count) in [
        ("word", 2),
        ("packed_word", 2),
        ("outside", 3),
        ("reversed", 4),
    ] {
        for index in 0..count {
            assert_eq!(
                connected(&found, &format!("top.{name}[{index}]")),
                ["<unconnected>"]
            );
        }
    }
    for index in 0..3 {
        assert_eq!(
            connected(&found, &format!("top.g[{index}]")),
            [format!("y[{index}]"), "<unconnected>".to_owned()]
        );
    }
}

#[test]
fn an_actual_of_an_instance_array_of_another_width_is_an_error() {
    // An actual is as wide as the port, or as the port times the elements,
    // and nothing else. Both references refuse the multi-element cases below. It is
    // reported once at the connection, whatever the elements, and the port
    // or the terminal is left unconnected.
    let found = plain(concat!(
        "module leaf(input a, input [1:0] b, output y);\n",
        "  assign y = a & b[0];\n",
        "endmodule\n",
        "module top;\n",
        "  wire [3:0] a, y, s;\n",
        "  wire [7:0] z;\n",
        "  wire [1:0] two;\n",
        "  wire [5:0] six;\n",
        "  leaf l[3:0] (two, z, y);\n",
        "  leaf k[3:0] (a, six, y);\n",
        "  buf b[3:0] (y[2:1], a);\n",
        "  buf c[3:0] (y, a[3:1]);\n",
        "  and d[1:0] (s[1:0], a, a);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:9:16: the port `a` of an instance array of 4 elements takes `1` bits, to each element, or `4` bits, split between them, and `two` has 2".to_owned(),
            "top.v:10:19: the port `b` of an instance array of 4 elements takes `2` bits, to each element, or `8` bits, split between them, and `six` has 6".to_owned(),
            "top.v:11:15: a terminal of a gate array of 4 gates takes `1` bit, to each gate, or `4` bits, split between them, and `y[2:1]` has 2".to_owned(),
            "top.v:12:18: a terminal of a gate array of 4 gates takes `1` bit, to each gate, or `4` bits, split between them, and `a[3:1]` has 3".to_owned(),
            "top.v:13:23: a terminal of a gate array of 2 gates takes `1` bit, to each gate, or `2` bits, split between them, and `a` has 4".to_owned(),
            "top.v:13:26: a terminal of a gate array of 2 gates takes `1` bit, to each gate, or `2` bits, split between them, and `a` has 4".to_owned(),
        ]
    );
    for element in 0..4 {
        let (high, low) = (2 * element + 1, 2 * element);
        assert_eq!(
            connected(&found, &format!("top.l[{element}]")),
            [
                "<unconnected>".to_owned(),
                format!("z[{high}:{low}]"),
                format!("y[{element}]")
            ]
        );
        assert_eq!(
            connected(&found, &format!("top.k[{element}]")),
            [
                format!("a[{element}]"),
                "<unconnected>".to_owned(),
                format!("y[{element}]")
            ]
        );
        assert_eq!(
            connected(&found, &format!("top.b[{element}]")),
            ["<unconnected>", &format!("a[{element}]")]
        );
        assert_eq!(
            connected(&found, &format!("top.c[{element}]")),
            [&format!("y[{element}]"), "<unconnected>"]
        );
    }
    for element in 0..2 {
        assert_eq!(
            connected(&found, &format!("top.d[{element}]")),
            [&format!("s[{element}]"), "<unconnected>", "<unconnected>",]
        );
    }
}

#[test]
fn an_actual_of_an_instance_array_that_is_not_read_is_reported_once() {
    // The bits an operator expression or a call holds are not read until a
    // process expression is typed: the connection is reported where it
    // stands and left unconnected, once for the whole array.
    let found = plain(concat!(
        "module leaf(input [1:0] a, output y);\n",
        "  assign y = |a;\n",
        "endmodule\n",
        "module top;\n",
        "  wire [1:0] a, y, c, two;\n",
        "  leaf l[1:0] (a & y, c);\n",
        "  and g[1:0] (two, a & y, a);\n",
        "  buf b[1:0] (two, {2{a[0]}});\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:6:16: an actual of an instance array of another kind, `a & y` (IEEE 1364-2005 clause 7, §12.1; IEEE 1800 clause 23, clause 28) is not elaborated yet".to_owned(),
            "top.v:7:20: an actual of an instance array of another kind, `a & y` (IEEE 1364-2005 clause 7, §12.1; IEEE 1800 clause 23, clause 28) is not elaborated yet".to_owned(),
        ]
    );
    assert!(!found.design.is_complete());
    assert_eq!(connected(&found, "top.l[1]"), ["<unconnected>", "c[1]"]);
    assert_eq!(connected(&found, "top.l[0]"), ["<unconnected>", "c[0]"]);
    assert_eq!(
        connected(&found, "top.g[1]"),
        ["two[1]", "<unconnected>", "a[1]"]
    );
    assert_eq!(
        connected(&found, "top.g[0]"),
        ["two[0]", "<unconnected>", "a[0]"]
    );
    // A replication is read by its bits.
    assert_eq!(connected(&found, "top.b[1]"), ["two[1]", "a[0]"]);
    assert_eq!(connected(&found, "top.b[0]"), ["two[0]", "a[0]"]);
}

#[test]
fn generated_instances_use_their_evaluated_parameters_and_parent_scope() {
    use iapyx::design::ParameterOrigin;

    let top = concat!(
        "module top;\n",
        "  parameter N = 2;\n",
        "  for (genvar i = 0; i < N; i++) begin : g\n",
        "    wire signal;\n",
        "    child #(.W(i + 3)) u (.a(signal));\n",
        "    initial $display(\"%0d\", i);\n",
        "  end\n",
        "  defparam g[1].u.W = 7;\n",
        "  if (0) begin : never unknown_module u(); end\n",
        "endmodule\n",
    );
    let child = concat!(
        "module child #(parameter int W = 1) (input wire a);\n",
        "  wire [W - 1:0] bus;\n",
        "endmodule\n",
    );
    let found = elaborate(
        vec![
            SourceFile::new("top.sv", Language::SystemVerilog.parse(top)),
            SourceFile::new("child.sv", Language::SystemVerilog.parse(child)),
        ],
        Some("top"),
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    assert!(design.is_complete());
    for (iteration, width, expected_origin) in [
        (0, 3, ParameterOrigin::Named),
        (1, 7, ParameterOrigin::Defparam),
    ] {
        let path = format!("top.g[{iteration}].u");
        let id = instance(&found, &path);
        assert_eq!(design.instance_path(id), path);
        let found_instance = design.instance(id);
        let enclosing = found_instance.parent_scope.unwrap();
        assert_eq!(
            design.find(&format!("top.g[{iteration}]")),
            Some(Found::Scope(enclosing))
        );
        assert_eq!(design.position(found_instance.loc).unwrap().file, "top.sv");
        let connection = found_instance.connections[0].expr.unwrap();
        let ExprKind::Ref(signal) = design.expr(connection).kind else {
            panic!("a signal reference")
        };
        assert_eq!(
            design.object_path(signal),
            format!("top.g[{iteration}].signal")
        );
        let bus = design.object(object(&found, &format!("{path}.bus")));
        assert_eq!(design.r#type(bus.ty).width(), Some(width));
        assert_eq!(design.position(bus.loc).unwrap().file, "child.sv");
        let parameter = design.object(object(&found, &format!("{path}.W")));
        let ObjKind::Param {
            value:
                Some(Const::Int {
                    value,
                    signed: true,
                }),
            default: Some(default),
            origin,
            value_loc: Some(value_loc),
            ..
        } = &parameter.kind
        else {
            panic!("an evaluated parameter")
        };
        assert_eq!(value.to_u128(), Some(u128::from(width)));
        assert_eq!(*origin, expected_origin);
        assert_eq!(design.position(*value_loc).unwrap().file, "top.sv");
        assert_eq!(design.sources().text(*default), Some("1"));
    }
    assert!(design.find("top.never").is_none());
    let root = design.roots()[0];
    let paths: Vec<_> = design
        .processes_of(root)
        .map(|id| design.scope_path(design.process(id).scope))
        .collect();
    assert_eq!(paths, ["top.g[0]", "top.g[1]"]);
}

/// An escaped identifier ends at the space after it (IEEE 1364-2005
/// §2.7.1), so the index of an element of an instance array follows that
/// space, while a dot or brackets inside an escaped name belong to the
/// name: `top.\a.b [1]` is an element of the array `\a.b` and `top.\a.b[1]`
/// is the one instance called `\a.b[1]`.
#[test]
fn a_path_tells_an_instance_index_from_the_brackets_of_an_escaped_name() {
    let found = plain(concat!(
        "module leaf; parameter V = 1, \\p.q = 2; endmodule\n",
        "module top;\n",
        "  leaf \\a.b [1:0] ();\n",
        "  leaf \\a.b[1] ();\n",
        "  defparam \\a.b [1].V = 9;\n",
        "  defparam \\a.b[1] .\\p.q = 10;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;

    let [top] = design.roots() else {
        panic!("one top-level instance, found {:?}", design.roots());
    };
    let children = design.children(*top);
    let paths: Vec<_> = children
        .iter()
        .map(|child| design.instance_path(*child))
        .collect();
    assert_eq!(paths, [r"top.\a.b [0]", r"top.\a.b [1]", r"top.\a.b[1] "]);
    for child in children {
        let path = design.instance_path(*child);
        assert_eq!(design.find(&path), Some(Found::Instance(*child)), "{path}");
    }
    assert_eq!(
        design.find(r"top.\a.b [1]"),
        Some(Found::Instance(children[1]))
    );
    assert_eq!(
        design.find(r"top.\a.b[1] "),
        Some(Found::Instance(children[2]))
    );
    assert_eq!(
        design.find(r"top.\a.b[1]"),
        Some(Found::Instance(children[2]))
    );

    for (path, value) in [
        (r"top.\a.b [0].V", 1),
        (r"top.\a.b [1].V", 9),
        (r"top.\a.b[1] .V", 1),
        (r"top.\a.b [1].\p.q ", 2),
        (r"top.\a.b[1] .\p.q ", 10),
    ] {
        assert!(
            matches!(
                &design.object(object(&found, path)).kind,
                ObjKind::Param { value: Some(v), .. } if *v == Const::int(value, 32, true)
            ),
            "{path}"
        );
    }
    assert!(design.find(r"top.\a").is_none());
    assert!(design.find(r"top.\a.b [2]").is_none());
}

/// A generate block has no module definition, so a net, a variable or an
/// event it declares is declared at once in the block: no port of a
/// header that lists names collects it.
#[test]
fn a_generate_block_declares_its_nets_variables_and_events_at_once() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  if (1) begin : g\n",
        "    wire w;\n",
        "    reg r;\n",
        "    event e;\n",
        "    initial @(e) r = w;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let Some(Found::Scope(block)) = design.find("top.g") else {
        panic!("no generate block: {}", found.render());
    };
    for (name, kind) in [
        ("w", ObjKind::Net(NetType::Wire)),
        ("r", ObjKind::Var),
        ("e", ObjKind::Event),
    ] {
        let declared = design.object(object(&found, &format!("top.g.{name}")));
        assert_eq!(declared.kind, kind, "{name}");
        assert_eq!(declared.scope, block, "{name}");
        assert!(design.find(&format!("top.{name}")).is_none(), "{name}");
    }
}

#[test]
fn a_generate_case_stops_evaluating_items_at_the_first_match() {
    for later in ["4097'hf0", "int'({<<{8'h0f}})"] {
        let source = format!(
            "module top;
               localparam [7:0] MODE = 1;
               case (MODE)
                 1: begin : active wire w; end
                 {later}: begin : other wire w; end
                 default: begin : fallback wire w; end
               endcase
             endmodule"
        );
        let found = systemverilog(&source);
        assert!(found.diagnostics.is_empty(), "{later}: {}", found.render());
        assert!(found.design.is_complete());
        assert!(found.design.find("top.active.w").is_some());
        assert!(found.design.find("top.other").is_none());
        assert!(found.design.find("top.fallback").is_none());
    }
}

#[test]
fn a_generate_case_selects_by_a_real_selector() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam real R = 2.5, N = -1.5, Z = -0.0, M = -3.0;\n",
        "  localparam T = 3;\n",
        "  localparam [7:0] X = 8'hx5;\n",
        "  localparam signed [7:0] S = -8'sd3;\n",
        "  case (R) 2: begin : int_item wire w; end 2.5: begin : equal wire w; end default: begin : fell_back wire w; end endcase\n",
        "  case (R) 2.0: begin : other wire w; end default: begin : other_fallback wire w; end endcase\n",
        "  case (N) -1.5: begin : negative wire w; end default: begin : negative_fallback wire w; end endcase\n",
        "  case (T) 2.5: begin : real_item wire w; end 3.0: begin : whole wire w; end default: begin : whole_fallback wire w; end endcase\n",
        "  case (Z) 0: begin : signed_zero wire w; end default: begin : signed_zero_fallback wire w; end endcase\n",
        "  case (R) R: begin : itself wire w; end endcase\n",
        "  case (1.0 / 0.0) 1.0 / 0.0: begin : infinite wire w; end default: begin : infinite_fallback wire w; end endcase\n",
        "  case (0.0 / 0.0) 0.0 / 0.0: begin : nan wire w; end default: begin : nan_fallback wire w; end endcase\n",
        "  case (R) X: begin : unknown wire w; end default: begin : unknown_fallback wire w; end endcase\n",
        "  case (M) S: begin : signed_item wire w; end default: begin : signed_fallback wire w; end endcase\n",
        "  case (S) -3.0: begin : signed_selector wire w; end default: begin : signed_selector_fallback wire w; end endcase\n",
        "  case (R) 5 / 2: begin : quotient wire w; end default: begin : quotient_fallback wire w; end endcase\n",
        "  localparam signed [7:0] NEG = -1;\n",
        "  case (NEG) 8'hff: begin : control_match wire w; end default: begin : control_fallback wire w; end endcase\n",
        "  case (NEG) 8'hff: begin : int_match wire w; end 0.5: begin : half wire w; end default: begin : mixed_fallback wire w; end endcase\n",
        "  case (NEG) 8'hff: begin : early wire w; end (R + 1): begin : sum wire w; end default: begin : sum_fallback wire w; end endcase\n",
        "  case (5.0) X: begin : real_selector_x wire w; end default: begin : real_selector_x_fallback wire w; end endcase\n",
        "  case (X) 5.0: begin : real_item_x wire w; end default: begin : real_item_x_fallback wire w; end endcase\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (block, taken) in [
        ("int_item", false),
        ("equal", true),
        ("fell_back", false),
        ("other", false),
        ("other_fallback", true),
        ("negative", true),
        ("negative_fallback", false),
        ("real_item", false),
        ("whole", true),
        ("whole_fallback", false),
        ("signed_zero", true),
        ("signed_zero_fallback", false),
        ("itself", true),
        ("infinite", true),
        ("infinite_fallback", false),
        ("nan", false),
        ("nan_fallback", true),
        ("unknown", false),
        ("unknown_fallback", true),
        ("signed_item", true),
        ("signed_fallback", false),
        ("signed_selector", true),
        ("signed_selector_fallback", false),
        ("quotient", false),
        ("quotient_fallback", true),
        ("control_match", true),
        ("control_fallback", false),
        ("int_match", false),
        ("half", false),
        ("mixed_fallback", true),
        ("early", false),
        ("sum", false),
        ("sum_fallback", true),
        ("real_selector_x", true),
        ("real_selector_x_fallback", false),
        ("real_item_x", true),
        ("real_item_x_fallback", false),
    ] {
        let scope = match found.design.find(&format!("top.{block}")) {
            Some(Found::Scope(scope)) => Some(scope),
            None => None,
            other => panic!("`top.{block}` is {other:?}"),
        };
        assert_eq!(scope.is_some(), taken, "top.{block}");
    }
}

/// A type parameter, an unpacked array parameter and a `string` parameter
/// are read into the design: the type parameter names the type of the
/// declarations that use it, the array holds its elements in order, and the
/// string keeps its text.
#[test]
fn type_array_and_string_parameters_are_read_into_the_design() {
    use iapyx::design::{Dim, ParameterOrigin, Type};

    let top = concat!(
        "module leaf #(type T = int, parameter logic [31:0] p [3:0] = '{1, 2, 3, 4}, ",
        "parameter string s = \"d\") ();\n",
        "endmodule\n",
        "module top #(type T = int) (input T a, output logic [7:0] y);\n",
        "  parameter type U = logic [7:0];\n",
        "  T x;\n",
        "  U z;\n",
        "  wire [$bits(T) - 1:0] w = a;\n",
        "  parameter logic [31:0] p [3:0] = '{1, 2, 3, 4};\n",
        "  parameter q [1:0] = '{1, 0};\n",
        "  localparam string s = \"bar\";\n",
        "  leaf #(bit [3:0], '{5, 6, 7, 8}, \"e\") u ();\n",
        "  leaf #(.p(p), .T(U)) v ();\n",
        "  leaf n ();\n",
        "  assign y = x[7:0];\n",
        "endmodule\n",
    );
    let found = systemverilog(top);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let design = &found.design;
    let type_of = |path: &str| design.object(object(&found, path)).ty;
    let ty = |path: &str| design.r#type(type_of(path)).clone();
    assert_eq!(ty("top.T"), Type::of(Element::Int));
    assert_eq!(ty("top.U"), Type::logic(vec![Dim::new(7, 0)], false));
    assert_eq!(ty("top.x"), Type::of(Element::Int));
    assert_eq!(ty("top.z"), Type::logic(vec![Dim::new(7, 0)], false));
    assert_eq!(ty("top.a"), Type::of(Element::Int));
    assert_eq!(ty("top.w"), Type::logic(vec![Dim::new(31, 0)], false));
    assert_eq!(
        ty("top.p"),
        Type {
            element: Element::Logic,
            packed: vec![Dim::new(31, 0)],
            unpacked: vec![Dim::new(3, 0)],
            signed: false,
        }
    );
    assert_eq!(
        ty("top.q"),
        Type {
            element: Element::Logic,
            packed: Vec::new(),
            unpacked: vec![Dim::new(1, 0)],
            signed: false,
        }
    );
    assert_eq!(ty("top.s"), Type::of(Element::String));
    assert_eq!(
        ty("top.u.T"),
        Type {
            element: Element::Bit,
            packed: vec![Dim::new(3, 0)],
            unpacked: Vec::new(),
            signed: false,
        }
    );
    assert_eq!(ty("top.v.T"), Type::logic(vec![Dim::new(7, 0)], false));
    assert_eq!(ty("top.n.T"), Type::of(Element::Int));
    let parameter = |path: &str| match &design.object(object(&found, path)).kind {
        ObjKind::Param { value, origin, .. } => (value.clone(), *origin),
        other => panic!("`{path}` is {other:?}"),
    };
    // A type parameter's value is the type its object names.
    assert_eq!(parameter("top.T").0, Some(Const::Type(type_of("top.T"))));
    assert_eq!(parameter("top.T").1, ParameterOrigin::Default);
    assert_eq!(parameter("top.u.T").1, ParameterOrigin::Positional);
    assert_eq!(parameter("top.v.T").1, ParameterOrigin::Named);
    assert_eq!(
        parameter("top.u.T").0,
        Some(Const::Type(type_of("top.u.T")))
    );
    let numbers = |from: u64, width: u32| {
        Some(Const::Array(
            (from..from + 4)
                .map(|n| Const::int(n, width, false))
                .collect(),
        ))
    };
    assert_eq!(parameter("top.p").0, numbers(1, 32));
    assert_eq!(parameter("top.u.p").0, numbers(5, 32));
    assert_eq!(parameter("top.v.p").0, numbers(1, 32));
    assert_eq!(
        parameter("top.q").0,
        Some(Const::Array(vec![
            Const::int(1, 1, false),
            Const::int(0, 1, false)
        ]))
    );
    assert_eq!(parameter("top.s").0, Some(Const::Str(b"bar".to_vec())));
    assert_eq!(parameter("top.u.s").0, Some(Const::Str(b"e".to_vec())));
    // A data type or an assignment pattern written as an override has no
    // expression; its value is on the child's parameter.
    let written = |path: &str| {
        design
            .instance(instance(&found, path))
            .params
            .iter()
            .map(|override_value| (override_value.name.clone(), override_value.value))
            .collect::<Vec<_>>()
    };
    let u = written("top.u");
    assert_eq!(u.len(), 3);
    assert_eq!((u[0].0.as_deref(), u[0].1), (None, None));
    assert_eq!((u[1].0.as_deref(), u[1].1), (None, None));
    assert_eq!(u[2].0.as_deref(), None);
    let ExprKind::Const(Const::Str(text)) = &design.expr(u[2].1.unwrap()).kind else {
        panic!("the override `\"e\"`");
    };
    assert_eq!(text, b"e");
    let v = written("top.v");
    assert_eq!(v[0].0.as_deref(), Some("p"));
    let ExprKind::Ref(array) = design.expr(v[0].1.unwrap()).kind else {
        panic!("the override `p` names the array parameter `p`");
    };
    assert_eq!(design.object_path(array), "top.p");
    assert_eq!(v[1].0.as_deref(), Some("T"));
    let ExprKind::Ref(source) = design.expr(v[1].1.unwrap()).kind else {
        panic!("the override `U` names the type parameter `U`");
    };
    assert_eq!(design.object_path(source), "top.U");
    assert!(written("top.n").is_empty());
}

/// An assignment pattern gives a parameter its values in the type of each
/// element: by position, by index key with a `default`, by a replication,
/// and, for a packed parameter, a vector or an integer atom type, one value
/// per bit from the left bound (IEEE 1800 §10.9). Each instance reads its
/// own, with its overrides.
#[test]
fn assignment_patterns_are_read_in_the_types_of_their_elements() {
    let top = concat!(
        "module leaf #(parameter int A[4] = '{default: 1, 1: 5}, ",
        "parameter int B[4] = '{2{1, 2}}, parameter logic [3:0] P = '{0: 1, default: 0}) ();\n",
        "endmodule\n",
        "module top;\n",
        "  parameter W = 2;\n",
        "  leaf u0();\n",
        "  leaf #(.A('{0: 9, default: 3}), .B('{4{7}}), .P('{3: 1, default: 0})) u1();\n",
        "  leaf #('{0: 1, default: 2}, '{0, 0, 2{1}}, '{default: 1'bx}) u2();\n",
        "  localparam int C[3] = '{default: 4};\n",
        "  localparam int D[0:2] = '{2: 8, 0: 6, default: 1};\n",
        "  localparam int R[2:0] = '{default: 5, 2: 1, 0: 7};\n",
        "  localparam logic [1:0] F [2] = '{2{2'b01}};\n",
        "  localparam int G[2][2] = '{'{default: 1}, '{default: 2}};\n",
        "  localparam int E[4] = '{W{W, W}};\n",
        "  localparam byte T = '{8{1'b1}};\n",
        "  localparam int N = '{default: 1'b0};\n",
        "  localparam logic [3:0] K = '{default: 1'bx};\n",
        "  localparam signed [3:0] S = '{4'd3, 4'd2, 4'd1, 4'd0};\n",
        "  localparam bit [7:0] B2 = '{8'hff, 8'h00, 8'hff, 8'h00, 8'hff, 8'h00, 8'hff, 8'h00};\n",
        "endmodule\n",
    );
    let found = systemverilog(top);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let value = |path: &str| match &found.design.object(object(&found, path)).kind {
        ObjKind::Param { value, .. } => value.clone().unwrap_or_else(|| panic!("`{path}`")),
        other => panic!("`{path}` is {other:?}"),
    };
    let bits = |path: &str| match value(path) {
        Const::Int { value, .. } => value.to_string(),
        other => panic!("`{path}` is {other:?}"),
    };
    let numbers = |path: &str| match value(path) {
        Const::Array(elements) => elements
            .iter()
            .map(|element| match element {
                Const::Int { value, .. } => value.to_u128().expect("a known value"),
                other => panic!("`{path}` holds {other:?}"),
            })
            .collect::<Vec<_>>(),
        other => panic!("`{path}` is {other:?}"),
    };
    let element_bits = |path: &str| match value(path) {
        Const::Array(elements) => elements
            .iter()
            .map(|element| match element {
                Const::Int { value, .. } => value.to_string(),
                other => panic!("`{path}` holds {other:?}"),
            })
            .collect::<Vec<_>>(),
        other => panic!("`{path}` is {other:?}"),
    };
    assert_eq!(numbers("top.u0.A"), [1, 5, 1, 1]);
    assert_eq!(numbers("top.u1.A"), [9, 3, 3, 3]);
    assert_eq!(numbers("top.u2.A"), [1, 2, 2, 2]);
    assert_eq!(numbers("top.u0.B"), [1, 2, 1, 2]);
    assert_eq!(numbers("top.u1.B"), [7; 4]);
    assert_eq!(numbers("top.u2.B"), [0, 0, 1, 1]);
    assert_eq!(bits("top.u0.P"), "0001");
    assert_eq!(bits("top.u1.P"), "1000");
    assert_eq!(bits("top.u2.P"), "xxxx");
    assert_eq!(numbers("top.C"), [4; 3]);
    assert_eq!(numbers("top.D"), [6, 1, 8]);
    // From the left bound of the range: `R[2]`, `R[1]`, `R[0]`.
    assert_eq!(numbers("top.R"), [1, 5, 7]);
    assert_eq!(element_bits("top.F"), ["01", "01"]);
    match value("top.G") {
        Const::Array(rows) => {
            let rows: Vec<Vec<u128>> = rows
                .iter()
                .map(|row| match row {
                    Const::Array(elements) => elements
                        .iter()
                        .map(|element| match element {
                            Const::Int { value, .. } => value.to_u128().unwrap(),
                            other => panic!("an element is {other:?}"),
                        })
                        .collect(),
                    other => panic!("a row is {other:?}"),
                })
                .collect();
            assert_eq!(rows, [vec![1, 1], vec![2, 2]]);
        }
        other => panic!("`top.G` is {other:?}"),
    }
    assert_eq!(numbers("top.E"), [2; 4]);
    assert_eq!(bits("top.T"), "11111111");
    assert_eq!(bits("top.N"), (0..32).map(|_| "0").collect::<String>());
    assert_eq!(bits("top.K"), "xxxx");
    assert_eq!(bits("top.S"), "1010");
    assert_eq!(bits("top.B2"), "10101010");
}

#[test]
fn assignment_patterns_follow_declared_bounds_through_groups_and_defaults() {
    let found = systemverilog(
        r#"module top;
  localparam logic [0:3] P = '{1'b1, 1'b0, 1'b0, 1'b0};
  localparam logic [0:3] K = '{0: 1'b1, default: 1'b0};
  localparam logic [3:0] G = (('{1'b1, 1'b0, 1'b0, 1'b0}));
  localparam logic [0:0] V = '{1'b1};
  localparam int A[2][2] = ('{default: 5});
  localparam int ROW[4:3] = '{3, 7};
  localparam int B[2][2] = '{default: ROW};
  localparam int C[2][2] = '{default: ('{4, 8})};
  localparam int D[2][2][2] = '{default: 9};
  localparam logic [7:0] F[2][2] = '{default: '1};
  localparam int E[1] = '{0: 1, default: ROW[4]};
  localparam BIT_ORDER = P[0] && !P[3] && K[0] && !K[3];
  localparam FILLED = A[0][0] == 5 && A[0][1] == 5 && A[1][0] == 5 && A[1][1] == 5;
  localparam WHOLE_ROWS = B[0][0] == 3 && B[1][1] == 7 && C[0][0] == 4 && C[1][1] == 8;
  localparam DEEP_ROWS = D[0][0][0] == 9 && D[1][1][1] == 9;
  localparam FILLED_BITS = F[0][0] == 8'hff && F[1][1] == 8'hff;
  localparam EXPLICIT = E[0] == 1;
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    for (path, expected) in [
        ("top.P", "1000"),
        ("top.K", "1000"),
        ("top.G", "1000"),
        ("top.V", "1"),
        ("top.BIT_ORDER", "1"),
        ("top.FILLED", "1"),
        ("top.WHOLE_ROWS", "1"),
        ("top.DEEP_ROWS", "1"),
        ("top.FILLED_BITS", "1"),
        ("top.EXPLICIT", "1"),
    ] {
        let ObjKind::Param {
            value: Some(Const::Int { value, .. }),
            ..
        } = &found.design.object(object(&found, path)).kind
        else {
            panic!("`{path}` has no integer value");
        };
        assert_eq!(value.to_string(), expected, "{path}");
    }
}

/// Every reader of a constant expression reads a select of a named constant
/// through the typing layer's evaluator: a parameter initializer, a
/// declaration range, a generate condition, an instance override, a defparam
/// value and a `$display` probe give one value (IEEE 1364-2005 §5.2; IEEE
/// 1800-2017 §11.5.1). An indexed part select gives the `width` bits from its
/// base, upward or downward. Outside the declared range, and at an index
/// with an `x` or a `z`, a select reads the default of the type: `0` for a
/// two-state constant, `x` for a four-state one (§11.5.1, §6.11.2). An
/// element of an array read out of range reads the default of the element
/// type.
#[test]
fn every_reader_of_a_constant_expression_reads_a_select_through_the_typing_layer() {
    let declarations = concat!(
        "  localparam [15:0] P = 16'hABCD;\n",
        "  localparam logic [7:0] L = 8'hA5;\n",
        "  localparam bit [7:0] BB = 8'hA5;\n",
        "  localparam logic [7:0] LL = 8'hA5;\n",
        "  localparam int A[2] = '{1, 2};\n",
        "  localparam logic [31:0] W[2] = '{1, 2};\n",
        "  localparam UP = P[9+:6], DOWN = P[9-:6], BEYOND = L[6+:4];\n",
        "  localparam PAST = BB[9], PART = BB[9:6], BOTH = BB[3:-2], UNKNOWN = BB[2'bxx];\n",
        "  localparam ELEMENT = A[2];\n",
        "  localparam FOUR = LL[9], FOUR_PART = LL[9:6], FOUR_ELEMENT = W[2];\n",
    );
    let found = systemverilog(&format!(
        "module inner #(parameter V = 0); endmodule\nmodule top;\n{declarations}\
         \x20 wire [P[1+:3]:0] w;\n  wire [BB[9]:0] v;\n  inner #(P[9-:8]) u();\n  \
         inner d();\n  defparam d.V = P[15-:8];\n  \
         if (P[2+:2] == 3) begin : taken end else begin : skipped end\n  \
         if (BB[9] == 0) begin : two_state end else begin : not_two_state end\nendmodule\n"
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let bits = |path: &str| match &found.design.object(object(&found, path)).kind {
        ObjKind::Param {
            value: Some(Const::Int { value, .. }),
            ..
        } => value.clone(),
        other => panic!("`{path}` is {other:?}"),
    };
    for (path, expected) in [
        ("top.UP", "010101"),
        ("top.DOWN", "111100"),
        ("top.BEYOND", "xx10"),
        ("top.PAST", "0"),
        ("top.PART", "0010"),
        ("top.BOTH", "010100"),
        ("top.UNKNOWN", "0"),
        ("top.FOUR", "x"),
        ("top.FOUR_PART", "xx10"),
        ("top.FOUR_ELEMENT", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"),
        ("top.u.V", "11110011"),
        ("top.d.V", "10101011"),
    ] {
        assert_eq!(bits(path), Vec4::parse(expected).unwrap(), "{path}");
    }
    assert_eq!(bits("top.ELEMENT"), Vec4::filled(32, Bit::Zero));
    // A declaration range reads the same select through the design.
    let packed = |path: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, path)).ty)
            .packed
            .clone()
    };
    assert_eq!(packed("top.w"), vec![Dim::new(6, 0)]);
    assert_eq!(packed("top.v"), vec![Dim::new(0, 0)]);
    // A generate condition.
    for (block, taken) in [
        ("top.taken", true),
        ("top.skipped", false),
        ("top.two_state", true),
        ("top.not_two_state", false),
    ] {
        assert_eq!(found.design.find(block).is_some(), taken, "{block}");
    }
    // A `$display` probe.
    let program = format!(
        "module top;\n{declarations}  \
         initial $display(\"%m %0d %0d %0d %0d %0d\", P[15-:8], BB[9], A[2], LL[9], BB[3:-2]);\n\
         endmodule\n"
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(&program),
    )];
    assert_eq!(
        iapyx::elab::probe::lines(files, Some("top")).unwrap(),
        ["top 171 0 0 x 20"]
    );
}

#[test]
fn an_untaken_select_checks_the_index_without_executing_it() {
    let source = "module top;
           localparam [7:0] V = 8'hA5;
           localparam int A[2] = '{1, 2};
           function automatic int f(input int n);
             int x[];
             x = new[n];
             return n;
           endfunction
           localparam B = 1 ? 7 : V[f(-1)];
           localparam P = 0 ? V[f(-1)+:2] : 7;
           localparam E = 1 ? 7 : A[f(-1)];
           wire [(1 ? 7 : V[f(-1)]):0] w;";
    let found = systemverilog(&format!("{source} endmodule"));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let w = found.design.object(object(&found, "top.w"));
    assert_eq!(found.design.r#type(w.ty).packed, [Dim::new(7, 0)]);
    let probe = format!(r#"{source} initial $display("%m %0d", 1 ? 7 : A[f(-1)]); endmodule"#);
    assert_eq!(block_probe(&probe).unwrap(), ["top 7"]);
    for (name, signed) in [("B", false), ("P", false), ("E", true)] {
        assert_eq!(top_parameter(&found, name), Some(Const::int(7, 32, signed)));
    }

    let found = systemverilog(
        "module top; int i; localparam [7:0] V = 0; localparam int P = 1 ? 7 : V[V[i]]; endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "P"), Some(Const::int(7, 32, true)));

    let found = systemverilog(
        "module top; localparam [7:0] V = 0; localparam P = 1 ? 7 : V[1.5]; endmodule",
    );
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert_eq!(diagnostic.message, "`real` is not an integer");
    assert_eq!(
        found.design.sources().text(diagnostic.loc.unwrap()),
        Some("1.5")
    );
}

#[test]
fn a_type_query_in_a_constant_select_checks_its_functions_without_running_them() {
    // $bits needs only the fixed return type (IEEE 1800-2017 §20.6.2).
    // Each design uses idx only in the select. Running spin would exhaust the step budget.
    for (declaration, high) in [
        ("localparam P = V[$bits(idx())]; wire [P:0] w;", 1),
        ("localparam P = V[{$bits(idx()){1'b1}}]; wire [P:0] w;", 1),
        ("localparam P = V[$bits(idx()):0]; wire [P:0] w;", 2),
        ("localparam P = V[$bits(idx())+:2]; wire [P:0] w;", 3),
        ("localparam P = V[2+:$bits(idx())]; wire [P:0] w;", 1),
        ("localparam P = A[$bits(idx())]; wire [P:0] w;", 5),
        ("wire [V[$bits(idx())]:0] w;", 1),
    ] {
        let found = systemverilog(&format!(
            "module top;
               localparam [3:0] V = 4'b0110;
               localparam int A[2] = '{{2, 5}};
               function automatic bit spin(); while (1) ; return 0; endfunction
               function automatic bit idx(); return spin(); endfunction
               {declaration}
             endmodule"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{declaration}\n{}",
            found.render()
        );
        let w = found.design.object(object(&found, "top.w"));
        assert_eq!(
            found.design.r#type(w.ty).packed,
            [Dim::new(high, 0)],
            "{declaration}"
        );
    }
}

#[test]
fn a_type_query_in_a_constant_select_reports_an_error_in_a_referenced_function() {
    let found = systemverilog(
        "module top;
           localparam [3:0] V = 4'b0110;
           function automatic bit bad(); bit [MISSING:0] v; return 0; endfunction
           function automatic bit idx(); return bad(); endfunction
           localparam P = V[$bits(idx())];
         endmodule",
    );
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert_eq!(
        diagnostic.message,
        "`MISSING` is not a name this scope knows"
    );
    assert_eq!(
        found.design.sources().text(diagnostic.loc.unwrap()),
        Some("MISSING")
    );
}

/// Select bounds are integral expressions (IEEE 1800-2017 §11.5.1).
/// A type parameter can supply the argument of `$bits` inside a bound.
#[test]
fn a_select_requires_a_value_at_each_index_operand() {
    let module = |expr: &str| {
        format!(
            "module top; parameter type T = int; localparam [32:0] V = 33'h1_0000_0000;
               localparam int A[2] = '{{1, 2}}; localparam P = {expr}; endmodule"
        )
    };
    let found = systemverilog(&module("V[$bits(T)]"));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "P"), Some(Const::int(1, 1, false)));

    for select in [
        "V[T]", "V[T:0]", "V[7:T]", "V[T+:2]", "V[T-:2]", "V[0+:T]", "V[2-:T]", "A[T]",
    ] {
        for expr in [select.to_owned(), format!("1 ? 7 : {select}")] {
            let source = module(&expr);
            let found = systemverilog(&source);
            let [diagnostic] = found.diagnostics.as_slice() else {
                panic!("{expr}: {}", found.render());
            };
            assert_eq!(diagnostic.code, Code::Parameter, "{expr}");
            assert_eq!(diagnostic.message, "`int` is a type, not a value", "{expr}");
            let loc = diagnostic.loc.unwrap();
            assert_eq!(loc.start as usize, source.rfind('T').unwrap(), "{expr}");
            assert_eq!(found.design.sources().text(loc), Some("T"), "{expr}");
        }
    }
}

/// A conditional in a select evaluates its selected operand (§11.4.11).
/// Fixed bounds and indexed widths still need values to type a skipped select (§11.5.1).
#[test]
fn a_conditional_in_a_select_requires_only_the_selected_value() {
    let module = |expr: &str| {
        format!(
            "module top; int i; localparam [7:0] V = 8'hA5;
               localparam int A[2] = '{{1, 2}}; localparam int P = {expr}; endmodule"
        )
    };
    for (select, value) in [
        ("V[1 ? 0 : $bits(i)]", 1),
        ("V[1 ? 0 : i]", 1),
        ("A[1 ? 0 : i]", 1),
        ("V[(1 ? 0 : i) +: 2]", 1),
        ("V[0 +: (1 ? 2 : i)]", 1),
        ("V[(1 ? 2 : i):0]", 5),
    ] {
        for (expr, expected) in [(select.to_owned(), value), (format!("1 ? 7 : {select}"), 7)] {
            let found = systemverilog(&module(&expr));
            assert!(found.diagnostics.is_empty(), "{expr}: {}", found.render());
            assert_eq!(
                top_parameter(&found, "P"),
                Some(Const::int(expected, 32, true)),
                "{expr}"
            );
        }
    }

    for expr in [
        "V[1 ? i : 0]",
        "A[1 ? i : 0]",
        "V[(1 ? i : 0) +: 2]",
        "1 ? 7 : V[0 +: (1 ? i : 2)]",
        "1 ? 7 : V[(1 ? i : 2):0]",
    ] {
        let source = module(expr);
        let found = systemverilog(&source);
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{expr}: {}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Parameter, "{expr}");
        assert!(
            diagnostic.message.starts_with("`i` is a variable"),
            "{expr}: {}",
            found.render()
        );
        let loc = diagnostic.loc.unwrap();
        assert_eq!(loc.start as usize, source.rfind('i').unwrap(), "{expr}");
        assert_eq!(found.design.sources().text(loc), Some("i"), "{expr}");
        assert_eq!(top_parameter(&found, "P"), None, "{expr}");
    }
}

/// A declaration outside the value/type namespace cannot supply a select
/// index, even when the evaluator needs only its type (IEEE 1800-2017 §11.5.1).
#[test]
fn a_select_reports_a_name_that_has_no_value_or_type() {
    for name in ["u", "g", "e", "i"] {
        for select in [
            format!("V[{name}]"),
            format!("V[1 ? 0 : {name}]"),
            format!("V[$bits({name})]"),
            format!("V[{name}:0]"),
            format!("V[7:{name}]"),
            format!("V[{name}+:2]"),
            format!("V[0+:{name}]"),
            format!("A[{name}]"),
        ] {
            for expr in [select.clone(), format!("1 ? 7 : {select}")] {
                let source = format!(
                    "module leaf; endmodule\nmodule top; leaf u();
                       if (1) begin : g wire w; end event e; genvar i;
                       localparam [7:0] V = 8'hA5; localparam int A[2] = '{{1, 2}};
                       localparam P = {expr}; endmodule"
                );
                let found = systemverilog(&source);
                let [diagnostic] = found.diagnostics.as_slice() else {
                    panic!("{expr}: {}", found.render());
                };
                assert_eq!(diagnostic.code, Code::Parameter, "{expr}");
                assert_eq!(
                    diagnostic.message,
                    format!("`{name}` is not a name this scope knows"),
                    "{expr}"
                );
                let loc = diagnostic.loc.unwrap();
                assert_eq!(
                    loc.start as usize,
                    source.find(&expr).unwrap() + expr.rfind(name).unwrap(),
                    "{expr}"
                );
                assert_eq!(found.design.sources().text(loc), Some(name), "{expr}");
                assert_eq!(top_parameter(&found, "P"), None, "{expr}");
            }
        }
    }
}

#[test]
fn a_select_preserves_the_diagnostic_for_an_invalid_index_name() {
    for select in ["V[IDX]", "V[0+:IDX]", "A[IDX]", "V[A[IDX]]"] {
        for (declarations, name, at, message) in [
            (
                "localparam BAD = missing;",
                "BAD",
                "missing",
                "`missing` is not a name this scope knows",
            ),
            ("", "Q", "Q", "`Q` is used in its own definition"),
        ] {
            let select = select.replace("IDX", name);
            let source = format!(
                "module top; localparam [7:0] V = 0; localparam int A[2] = '{{1, 2}};
                   {declarations} localparam Q = {select}; endmodule"
            );
            let found = systemverilog(&source);
            let [diagnostic] = found.diagnostics.as_slice() else {
                panic!("{select}: {}", found.render());
            };
            assert_eq!(diagnostic.code, Code::Parameter, "{select}");
            assert_eq!(diagnostic.message, message, "{select}");
            let loc = diagnostic.loc.unwrap();
            assert_eq!(loc.start as usize, source.rfind(at).unwrap(), "{select}");
            assert_eq!(found.design.sources().text(loc), Some(at), "{select}");
            assert_eq!(top_parameter(&found, "Q"), None, "{select}");
        }
    }
}

/// A real is no index of a select: the index, the base and the width of a
/// select are integral expressions (IEEE 1800-2017 §11.5.1). Verilator 5.054
/// rejects `V[R]` and converts the real for `A[R]`, reading `A[3]`, with a
/// warning; elaboration rejects each at the real, as the typing layer reports
/// it. Until #515 it read `A[R]` as the default value of the element.
#[test]
fn a_real_index_of_a_select_is_an_error_at_the_real() {
    for (select, real) in [
        ("A[R]", "R]"),
        ("V[R]", "R]"),
        ("V[R][0]", "R]"),
        ("V[2.0+:2]", "2.0"),
        ("V[2+:2.0]", "2.0"),
    ] {
        let text = format!(
            "module top;\n  localparam [7:0] V = 8'hA5; localparam int A[4] = '{{1, 2, 3, 4}};\n  \
             localparam real R = 2.5;\n  localparam X = {select};\nendmodule\n"
        );
        let at = text.rfind(real).unwrap();
        let column = text[..at].rsplit('\n').next().unwrap().chars().count() + 1;
        let found = systemverilog(&text);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:4:{column}: `real` is not an integer")],
            "{select}"
        );
        assert_eq!(top_parameter(&found, "X"), None, "{select}");
    }
}

/// A select after a parenthesized expression, `(A)[3:1]`, is a syntax
/// error: `primary` ends a parenthesized expression at its closing
/// parenthesis, and only a name, a concatenation and a replication take a
/// select (IEEE 1800-2017 Annex A.8.1). Icarus Verilog 13.0 and Verilator
/// 5.054 report the error at the bracket, as the parser does here in both
/// languages, and the parameter keeps nothing of the select.
#[test]
fn a_select_after_a_parenthesized_expression_is_a_syntax_error() {
    let text = concat!(
        "module top;\n",
        "  localparam [7:0] A = 8'h5A;\n",
        "  localparam X1 = (A)[3:1];\n",
        "endmodule\n",
    );
    let at = text.find("[3:1]").unwrap();
    let column = text[..at].rsplit('\n').next().unwrap().chars().count() + 1;
    let readers: [(Reader, &str); 2] = [(plain, "top.v"), (systemverilog, "top.sv")];
    for (read, file) in readers {
        let found = read(text);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("{file}:3:{column}: expected `;`, found `[`")],
            "{file}:\n{}",
            found.render()
        );
        let (width, value) = match &found.design.object(object(&found, "top.X1")).kind {
            ObjKind::Param {
                value: Some(Const::Int { value, .. }),
                ..
            } => (value.width(), value.clone()),
            other => panic!("{file}: `top.X1` is {other:?}"),
        };
        assert_eq!((width, value.to_u128()), (8, Some(0x5A)), "{file}");
    }
}

/// A bit select, a part select and an indexed part select after a
/// concatenation or after a replication read the operands as one unsigned
/// vector (IEEE 1800-2017 Annex A.8.1, A.8.4; §11.4.12), as the same select
/// reads a constant of a name (§11.5.1): a position outside the vector
/// reads the default of a four-state type, `x`. A concatenation, a
/// replication and the select after them are read by the typing layer's
/// evaluator wherever elaboration reads a constant, so
/// `tests/typing_sv.rs` reads the same expressions in a flat scope, and
/// this test reads them where elaboration does: in a parameter, with the
/// width of the select, in a declaration range, as an override, in a
/// generate condition and on an operand of another concatenation. Icarus
/// Verilog 13.0 reports a syntax error at each select; Verilator 5.054
/// reads `10101001`, `10010110`, `00101101` and `0` for X2 to X5, a
/// four-state constant being read as `0` outside its range. The grammar
/// takes one select, written in the direction of the vector: Verilator
/// 5.054 rejects a second select and a select of a replication with a count
/// of zero, and reads `[2:9]` as indices 16:9 (the selection of `[9+:8]`),
/// warning that the range is ascending and out of range.
///
/// A replication with a count of zero inside a concatenation, alone or in
/// its parentheses, has no bits and is ignored beside at least one operand
/// of a positive size (IEEE 1364-2005 §5.4; IEEE 1800-2017 §11.4.12.1).
/// Icarus Verilog 13.0 and Verilator 5.054 both read `10100101` for
/// `{ {0{A}}, B }` and `{ ({0{A}}), B }` and `1010010110100101` for
/// `{2{ {0{A}}, B }}` in both languages, and reject `{0{A}}`, `{ {0{A}} }`,
/// `{ ({0{A}}) }`, `{ {0{A}}, {0{B}} }`, `{3{ {0{A}} }}` and a real among
/// the operands of a replication with a count of zero, as elaboration does
/// in the words of the typing layer. The operand of no bits leaves the
/// state type of the vector to the operands that remain. A replication
/// with a positive count carries its operands' state type.
#[test]
fn a_select_after_a_concatenation_or_a_replication_is_read() {
    let top = concat!(
        "module inner #(parameter V = 0); endmodule\n",
        "module padded #(parameter N = 0); localparam Z = {{N{1'b0}}, 8'hA5}; endmodule\n",
        "module top;\n",
        "  localparam [7:0] A = 8'h5A, B = 8'hA5;\n",
        "  localparam bit [7:0] T = 8'hA5;\n",
        "  localparam Z0 = {{0{1'b0}}, T};\n",
        "  localparam Z1 = { {0{A}}, B };\n",
        "  localparam Z2 = { {0{A}}, B, {0{B}} };\n",
        "  localparam Z3 = { A[7:4], {0{B}}, A[3:0] };\n",
        "  localparam Z4 = { {0{ {A, B} }}, A };\n",
        "  localparam Z5 = { {0{A}}, T }[8];\n",
        "  localparam Z6 = { {2{T}}, T }[24];\n",
        "  localparam Z7 = {2{ {0{A}}, B }};\n",
        "  localparam Z8 = {2{ {0{A}}, T }}[16];\n",
        "  localparam Z9 = {3{ {0{A}}, {0{B}}, B, {0{A}} }};\n",
        "  localparam ZA = { ({0{A}}), B };\n",
        "  localparam ZB = { {2{A}}, T }[24];\n",
        "  padded u0();\n",
        "  padded #(.N(2)) u2();\n",
        "  padded #(.N(3)) u3();\n",
        "  localparam X2 = {A, B}[9:2];\n",
        "  localparam X3 = {2{A}}[9:2];\n",
        "  localparam X4 = {A, B}[9+:8];\n",
        "  localparam X5 = {A, B}[3];\n",
        "  localparam BITS = $bits({A, B}[9:2]);\n",
        "  localparam NESTED = { {2{A}}[3:0], B[1:0] };\n",
        "  wire [{A, B}[11:4]:0] w;\n",
        "  inner #({2{A}}[6:1]) u();\n",
        "  if ({A, B}[15:12] == 4'b0101) begin : taken end else begin : skipped end\n",
        "endmodule\n",
    );
    let found = systemverilog(top);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let integer = |path: &str| match &found.design.object(object(&found, path)).kind {
        ObjKind::Param {
            value: Some(Const::Int { value, .. }),
            ..
        } => (value.width(), value.clone()),
        other => panic!("`{path}` is {other:?}"),
    };
    for (path, width, expected) in [
        ("top.X2", 8, "10101001"),
        ("top.X3", 8, "10010110"),
        ("top.X4", 8, "x0101101"),
        ("top.X5", 1, "0"),
        ("top.NESTED", 6, "101001"),
        ("top.u.V", 6, "101101"),
        ("top.Z0", 8, "10100101"),
        ("top.Z1", 8, "10100101"),
        ("top.Z2", 8, "10100101"),
        ("top.Z3", 8, "01011010"),
        ("top.Z4", 8, "01011010"),
        ("top.Z5", 1, "0"),
        ("top.Z6", 1, "0"),
        ("top.Z7", 16, "1010010110100101"),
        ("top.Z8", 1, "0"),
        ("top.Z9", 24, "101001011010010110100101"),
        ("top.ZA", 8, "10100101"),
        ("top.ZB", 1, "x"),
        ("top.u0.Z", 8, "10100101"),
        ("top.u2.Z", 10, "0010100101"),
        ("top.u3.Z", 11, "00010100101"),
    ] {
        assert_eq!(
            integer(path),
            (width, Vec4::parse(expected).unwrap()),
            "{path}"
        );
    }
    assert_eq!(integer("top.BITS").1.to_u128(), Some(8));
    assert_eq!(
        found
            .design
            .r#type(found.design.object(object(&found, "top.w")).ty)
            .packed,
        vec![Dim::new(170, 0)]
    );
    assert!(found.design.find("top.taken").is_some());
    assert!(found.design.find("top.skipped").is_none());

    let text = concat!(
        "module top;\n",
        "  localparam [7:0] B = 8'hA5;\n",
        "  parameter [63:0] N = 0;\n",
        "  localparam Z = {{0{1'b0}}, B};\n",
        "  localparam ZN = {{N{1'b0}}, B};\n",
        "  localparam ZE = {B, {0{1'b0}}};\n",
        "  localparam ZR = {2{ {129'd0{1'b0}}, B }};\n",
        "endmodule\n",
    );
    let readers: [(Reader, &str); 2] = [(plain, "top.v"), (systemverilog, "top.sv")];
    for (read, file) in readers {
        let found = read(text);
        assert!(found.diagnostics.is_empty(), "{file}:\n{}", found.render());
        assert!(found.design.is_complete(), "{file}");
        for (path, width, expected) in [
            ("top.Z", 8, "10100101"),
            ("top.ZN", 8, "10100101"),
            ("top.ZE", 8, "10100101"),
            ("top.ZR", 16, "1010010110100101"),
        ] {
            let (found_width, value) = match &found.design.object(object(&found, path)).kind {
                ObjKind::Param {
                    value: Some(Const::Int { value, .. }),
                    ..
                } => (value.width(), value.clone()),
                other => panic!("{file}: `{path}` is {other:?}"),
            };
            assert_eq!(
                (found_width, value),
                (width, Vec4::parse(expected).unwrap()),
                "{file}: {path}"
            );
        }
    }

    // The forms both references reject, in the words of the typing layer
    // that reads them: errors of the design where the standard forbids them
    // (IEEE 1800-2017 §11.5.1, §11.4.12.1), and a select of a replication
    // with a zero count, which names no bit, as not read yet.
    let alone = "a replication with a count of zero shall appear only in a concatenation with an \
                 operand of a positive size";
    for (initializer, reported, code, message) in [
        (
            "{A, B}[2:9]",
            "[2:9]",
            Code::Parameter,
            "the left bound of a part-select is on the wrong side of its right bound for the \
             declared direction",
        ),
        (
            "{0{A}}",
            "{0{A}}",
            Code::Parameter,
            "a replication count shall be positive",
        ),
        ("{ {0{A}} }", "{ {0{A}} }", Code::Parameter, alone),
        (
            "{ {0{A}}, {0{B}} }",
            "{ {0{A}}, {0{B}} }",
            Code::Parameter,
            alone,
        ),
        ("{3{ {0{A}} }}", "{ {0{A}} }", Code::Parameter, alone),
        ("{ ({0{A}}) }", "{ ({0{A}}) }", Code::Parameter, alone),
        (
            "{ {0{1.5}}, 4'hF }",
            "1.5",
            Code::Parameter,
            "an operand of a concatenation shall be integral, and this is a real",
        ),
        (
            "{ {0{A}}[3], 4'hF }",
            "{0{A}}[3]",
            Code::Unsupported,
            "a select of a replication with a zero count (IEEE 1364-2005 §5.4; IEEE 1800 \
             clause 11) is not elaborated yet",
        ),
        (
            "{ {64'hx000_0000_0000_0000{A}}, B }",
            "64'hx000_0000_0000_0000",
            Code::Parameter,
            "a replication count shall be constant",
        ),
        (
            "{ {64'h1_0000_0000{A}}, B }",
            "{64'h1_0000_0000{A}}",
            Code::Parameter,
            "the replication is too wide",
        ),
    ] {
        let text = format!(
            "module top;\n  localparam [7:0] A = 8'h5A, B = 8'hA5;\n  localparam X = {initializer};\nendmodule\n"
        );
        let at = text.find(reported).unwrap();
        let column = text[..at].rsplit('\n').next().unwrap().chars().count() + 1;
        let found = systemverilog(&text);
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{initializer}: {}", found.render());
        };
        assert_eq!(diagnostic.code, code, "{initializer}");
        assert_eq!(diagnostic.message, message, "{initializer}");
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:3:{column}: {message}")],
            "{initializer}"
        );
        // An error of the design leaves it read whole; a construct not read
        // yet leaves it incomplete.
        assert_eq!(
            found.design.is_complete(),
            code != Code::Unsupported,
            "{initializer}"
        );
    }
}

/// `c ? a : b` is read through the typing layer's evaluator (IEEE 1364-2005
/// §5.1.9; IEEE 1800-2017 §11.4.11): the arm a known condition selects is
/// evaluated and the other is typed and not run, so a name of a net or a
/// variable in the arm left is no error, as Verilator 5.054 reads it; Icarus
/// Verilog 13.0 rejects a variable anywhere in a constant expression. An
/// unknown bit that only the evaluation of the arm left would produce is not
/// seen, where a select after a concatenation reads the state type of each
/// operand (§11.4.12, §11.5.1, §6.11.2), and an unknown bit in the arm
/// selected, or an arm of a four-state type, is read as before. The typing
/// layer reads the same rows in
/// `tests/typing_sv.rs::computed_and_cast_operands_of_a_concatenation_have_the_state_type_of_their_operands`.
#[test]
fn a_conditional_evaluates_the_arm_a_known_condition_selects_and_not_the_other() {
    for (expression, expected) in [
        ("{YES ? A : (A / ZERO), B}[9+:8]", "00101101"),
        ("{NO ? (A / ZERO) : A, B}[9+:8]", "00101101"),
        ("{YES ? ((A / ZERO) & ZERO) : ZERO, B}[16]", "x"),
        ("{NO ? ((A / ZERO) & ZERO) : ZERO, B}[16]", "0"),
        ("{YES ? A : $clog2(X), B}[40+:8]", "00000000"),
        ("{YES ? A : C, B}[9+:8]", "x0101101"),
        ("{YES ? A : 8'hx0, B}[9+:8]", "x0101101"),
    ] {
        let found = systemverilog(&format!(
            "module top;
                localparam bit [7:0] A = 8'h5a, B = 8'ha5, ZERO = 0;
                localparam logic [7:0] C = 8'h5a, X = 8'hx0;
                localparam bit YES = 1, NO = 0;
                localparam Q = {expression};
              endmodule"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{expression}: {}",
            found.render()
        );
        let Some(Const::Int { value, .. }) = top_parameter(&found, "Q") else {
            panic!("expected an integral parameter for {expression}")
        };
        assert_eq!(value, Vec4::parse(expected).unwrap(), "{expression}");
    }
    // A net or a variable in the arm left is not evaluated (§11.4.11), and
    // a name that no scope declares is still reported where the arm is
    // typed.
    let found = systemverilog(
        "module top;
           localparam bit [7:0] A = 8'h5a;
           localparam bit Y = 1, N = 0;
           wire [7:0] w = 8'h77;
           int v;
           localparam T = Y ? 1 : w, U = N ? w : 1;
           localparam [7:0] W = Y ? A : w[3:0];
           localparam V = Y ? 1 : v;
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    // The signedness of both arms is the conditional's: the net is unsigned
    // and the variable `int` is signed.
    for (name, signed) in [("T", false), ("U", false), ("V", true)] {
        assert_eq!(top_parameter(&found, name), Some(Const::int(1, 32, signed)));
    }
    assert_eq!(top_parameter(&found, "W"), Some(Const::int(0x5a, 8, false)));
    let found = systemverilog(
        "module top;
           localparam bit Y = 1;
           localparam T = Y ? 1 : missing;
         endmodule",
    );
    assert!(
        problems(&found, Severity::Error)
            .iter()
            .any(|problem| problem.contains("`missing`")),
        "{}",
        found.render()
    );
    // The width and the signedness of both arms are the conditional's, and
    // its arms are its context-determined operands: in a 16-bit expression
    // the sum in the arm selected is 16 bits wide, `10e` and not `0e`, as
    // Icarus Verilog 13.0 and Verilator 5.054 read it (IEEE 1800-2017
    // §11.8.2, Table 11-21).
    let found = systemverilog(
        "module top;
            localparam bit [7:0] A = 8'h5a, ZERO = 0;
            localparam bit YES = 1;
            localparam W = YES ? A : 16'h0000;
            localparam S = YES ? 8'sh5A : (signed'(A) / signed'(ZERO));
            localparam U = YES ? A : (A / ZERO);
            localparam D = (YES ? (A + A + A) : ZERO) + 16'd0;
          endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, width, is_signed) in [("W", 16, false), ("S", 8, true), ("U", 8, false)] {
        match &found
            .design
            .object(object(&found, &format!("top.{name}")))
            .kind
        {
            ObjKind::Param {
                value: Some(Const::Int { value, signed }),
                ..
            } => {
                assert_eq!(value.width(), width, "{name}");
                assert_eq!(*signed, is_signed, "{name}");
            }
            other => panic!("`{name}` is {other:?}"),
        }
    }
    assert_eq!(top_parameter(&found, "U"), Some(Const::int(0x5a, 8, false)));
    assert_eq!(
        top_parameter(&found, "D"),
        Some(Const::int(0x10e, 16, false))
    );
}

/// `c ? a : b` gives one value where the initializer of a parameter reads
/// it and where the body of a constant function does (IEEE 1364-2005
/// §5.1.9; IEEE 1800-2017 §11.4.11): both are read by the typing layer's
/// evaluator, the first over the scope of the instance and the second in
/// the frame of the function. Each function returns whether the expression
/// in its body is the value the parameter beside it took.
#[test]
fn a_conditional_gives_one_value_in_a_parameter_and_in_a_constant_function() {
    for (expression, comparison) in [
        ("X ? 8'h0F : 8'hF0", "==="),
        ("1 ? 1 : 1 / 0", "==="),
        ("P ? V : 8'h0F", "==="),
        ("P ? \"a\" : \"bcd\"", "==="),
        ("X ? 1 : 2 / 0", "==="),
        ("P ? S : 66", "=="),
        ("P ? 66 : S", "=="),
        ("NAN ? 1 : 2", "==="),
        ("NAN ? 1.5 : 2.5", "=="),
        ("P ? R : 0.5", "=="),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  {EVALUATOR_PROBE_DECLARATIONS}\n  \
             localparam PROBE = {expression};\n  function automatic bit same();\n    \
             return ({expression}) {comparison} PROBE;\n  endfunction\n  \
             localparam SAME = same();\nendmodule\n"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{expression}: {}",
            found.render()
        );
        assert_eq!(
            top_parameter(&found, "SAME"),
            Some(Const::int(1, 1, false)),
            "{expression}"
        );
    }
}

/// A parameter initializer and a constant function both apply the string
/// rule of IEEE 1800-2017 §11.4.11 and Table 7-1. The bare packed integral
/// arms exercise iapyx's extension alongside explicitly cast string arms.
#[test]
fn an_ambiguous_string_conditional_returns_the_common_string_or_the_empty_string() {
    const DECLARATIONS: &str = r#"localparam logic X = 1'bx, Z = 1'bz;
        localparam string S = "ab", SAME = "ab", OTHER = "cd", PREFIX = "a";
        localparam [7:0] V = 8'hA5;"#;
    for predicate in ["X", "Z"] {
        for arms in [
            "S : S",
            "S : SAME",
            "S : \"ab\"",
            "string'(32'h00006162) : S",
            "16'h6162 : S",
            "S : 16'h6162",
            // A byte that is 0 gives no character, so these agree as strings
            // though their vectors differ in width.
            "32'h00006162 : S",
            "S : 32'h00006162",
        ] {
            let found = systemverilog(&format!(
                "module top; {DECLARATIONS}
                   localparam T = {predicate} ? {arms};
                   function automatic bit f(); return ({predicate} ? {arms}) == S; endfunction
                   localparam U = f();
                   localparam C = T[1];
                 endmodule"
            ));
            assert!(
                found.diagnostics.is_empty(),
                "{predicate} ? {arms}: {}",
                found.render()
            );
            assert_eq!(top_parameter(&found, "T"), Some(Const::Str(b"ab".to_vec())));
            assert_eq!(top_parameter(&found, "U"), Some(Const::int(1, 1, false)));
            assert_eq!(top_parameter(&found, "C"), Some(Const::int(98, 8, true)));
        }
        for arms in [
            "S : OTHER",
            "S : PREFIX",
            "S : string'(66)",
            "S : 16'h6364",
            "S : 66",
            "66 : S",
            "V : S",
        ] {
            let found = systemverilog(&format!(
                "module top; {DECLARATIONS}
                    localparam string T = {predicate} ? {arms};
                    function automatic int f();
                        string result;
                        result = {predicate} ? {arms};
                        return result.len();
                    endfunction
                    localparam N = f();
                  endmodule"
            ));
            assert!(
                found.diagnostics.is_empty(),
                "{predicate} ? {arms}: {}",
                found.render()
            );
            assert_eq!(top_parameter(&found, "T"), Some(Const::Str(Vec::new())));
            assert_eq!(top_parameter(&found, "N"), Some(Const::int(0, 32, true)));
        }
    }
}

/// An arm a conditional selects that is reported as illegal gives the
/// expression around it no value: no operator masks it into data, whether it
/// reads the conditional as an operand, a comparison operand or a shift or
/// power operand. A genuine `x` in its place is data and the mask gives 0.
#[test]
fn a_failed_conditional_arm_gives_the_expression_around_it_no_value() {
    for expression in [
        "0 & (1 ? w : 0)",
        "(1 ? w : 0) & 0",
        "(1 ? w : 0)",
        "~(1 ? w : 0)",
        "(1 ? w : 0) << 1",
        "2 ** (1 ? w : 0)",
        "(1 ? w : 0) == 0",
        "(1 ? w : 0) + 1",
    ] {
        let found = systemverilog(&format!(
            "module top; wire w; localparam P = {expression}; endmodule"
        ));
        assert!(!found.diagnostics.is_empty(), "{expression}: no diagnostic");
        assert_eq!(top_parameter(&found, "P"), None, "{expression}");
    }
    let found = systemverilog("module top; localparam P = 0 & (1 ? 1'bx : 0); endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "P"), Some(Const::int(0, 32, false)));
}

/// An array query over a conditional of two array arms reads the packed
/// bounds the arms declare, in an initializer as in a constant function
/// (IEEE 1800-2017 §11.4.11, §20.7): not the bounds rebuilt from the width
/// of a value. Verilator 5.054 gives the same answer for the conditional
/// and for the array named.
#[test]
fn an_array_query_over_a_conditional_keeps_the_packed_range() {
    for (range, queries) in [
        (
            "[0:7]",
            [("$left", 0), ("$right", 7), ("$increment", -1i64)],
        ),
        ("[11:4]", [("$low", 4), ("$high", 11), ("$increment", 1)]),
        ("[0:0]", [("$left", 0), ("$right", 0), ("$size", 1)]),
    ] {
        for (query, expected) in queries {
            let found = systemverilog(&format!(
                "module top;
                   localparam logic {range} A[2] = '{{default: '0}};
                   localparam int NAMED = {query}(A, 2);
                   localparam int DIRECT = {query}(1 ? A : A, 2);
                   function automatic int f();
                     return {query}(1 ? A : A, 2);
                   endfunction
                   localparam int FN = f();
                 endmodule"
            ));
            assert!(
                found.diagnostics.is_empty(),
                "{range} {query}: {}",
                found.render()
            );
            for name in ["NAMED", "DIRECT", "FN"] {
                assert_eq!(
                    top_parameter(&found, name),
                    Some(Const::int((expected & 0xFFFF_FFFF) as u64, 32, true)),
                    "{range} {query} {name}"
                );
            }
        }
    }
}

/// The branches of a conditional may be of one aggregate type, and the
/// conditional is then that array (IEEE 1800-2017 §11.4.11): a parameter
/// declared with the array type takes it, whichever arm the condition
/// selects. Verilator 5.054 reads this and refuses the conditional as the
/// value of a parameter with no written type; Icarus Verilog 13.0 does not
/// read an unpacked array parameter. A parameter with no written type
/// refuses the array here, as it refuses the array parameter by name.
#[test]
fn a_conditional_of_two_array_arms_is_the_array() {
    for condition in ["P", "!P"] {
        let found = systemverilog(&format!(
            "module top;
               parameter P = 8;
               localparam int A[4] = '{{1, 2, 3, 4}};
               localparam int AR[4] = {condition} ? A : A;
               localparam E0 = AR[0], E3 = AR[3];
             endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let Some(Const::Array(elements)) = top_parameter(&found, "AR") else {
            panic!("`AR` is not an array: {:?}", top_parameter(&found, "AR"));
        };
        assert_eq!(elements.len(), 4);
        assert_eq!(top_parameter(&found, "E0"), Some(Const::int(1, 32, true)));
        assert_eq!(top_parameter(&found, "E3"), Some(Const::int(4, 32, true)));
    }
    for value in ["P ? A : A", "A"] {
        let found = systemverilog(&format!(
            "module top;
               parameter P = 8;
               localparam int A[4] = '{{1, 2, 3, 4}};
               localparam AR = {value};
             endmodule"
        ));
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|problem| problem.contains("takes an expression, not an array")),
            "{value}: {:?}",
            problems(&found, Severity::Error)
        );
    }
}

/// An operator reads the typical `min:typ:max` value in its own context, not
/// widened by the other two values, and a skipped conditional whose predicate
/// is a constant call still leaves its untaken arm unread (IEEE 1800-2017
/// §11.11, §11.4.11).
#[test]
fn operators_keep_the_typical_value_width_and_skipped_predicate_calls_fold() {
    let found = systemverilog(
        "module top; string s;
           function automatic bit one(); return 1'b1; endfunction
           function automatic bit choose(); return one(); endfunction
           localparam bit YES = choose();
           localparam V = (16'd0 : ((4'd8 + 4'd8) >> 1) : 16'd0);
           localparam A = +(16'd0 : ((4'd8 + 4'd8) >> 1) : 16'd0);
           localparam B = 1'b0 | (16'd0 : ((4'd8 + 4'd8) >> 1) : 16'd0);
           localparam C = |(16'd0 : (4'd8 + 4'd8) : 16'd0);
           localparam D = 0 && (choose() ? 1 : $bits(s));
           localparam E = 1 || (choose() ? 1 : $bits(s));
           localparam F = 0 -> (choose() ? 1 : $bits(s));
           localparam OK = 0 && (YES ? 1 : $bits(s));
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["V", "A", "B", "C", "D", "OK"] {
        let value = top_parameter(&found, name).and_then(|value| match value {
            Const::Int { value, .. } => value.to_u64(),
            _ => None,
        });
        assert_eq!(value, Some(0), "{name}");
    }
    for name in ["E", "F"] {
        let value = top_parameter(&found, name).and_then(|value| match value {
            Const::Int { value, .. } => value.to_u64(),
            _ => None,
        });
        assert_eq!(value, Some(1), "{name}");
    }
}

/// An unbased unsized literal is one bit in a self-determined operand
/// (IEEE 1800-2017 §5.7.1), including as the typical expression (§11.11).
#[test]
fn min_typ_max_with_an_unbased_literal_in_a_self_determined_operand() {
    const TRIPLE: &str = "(16'd0 : '1 : 16'd0)";
    for operand in ["V", TRIPLE] {
        let found = systemverilog(&format!(
            "module top;
               localparam V = {TRIPLE}, X = ^{operand}, N = ~^{operand},
                          P = 4'd1 << {operand}, Q = 4'd2 ** {operand};
             endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        for (name, value, width) in [("X", 1, 1), ("N", 0, 1), ("P", 2, 4), ("Q", 2, 4)] {
            assert_eq!(
                top_parameter(&found, name),
                Some(Const::int(value, width, false)),
                "{operand} in {name}"
            );
        }
    }
}

/// A skipped call checks whether its conditional reads the runtime string
/// without running the function itself (IEEE 1800-2017 §11.4.7, §11.4.11).
#[test]
fn skipped_function_bodies_check_the_selected_conditional_query() {
    for query in ["$bits(s)", "$size(s)", "$high(s)"] {
        for (formal, local, predicate, procedural, actual) in [
            ("", "", "yes()", false, ""),
            ("input bit flag", "", "flag", false, "1"),
            ("input bit flag = 1", "", "flag", false, ""),
            ("", "bit flag = 1;", "flag", false, ""),
            ("", "bit flag = 1;", "flag", true, ""),
            ("input bit flag", "", "flag", true, "0"),
        ] {
            for (yes, no, needs_value) in [("1", query, false), (query, "1", true)] {
                let helper = if predicate == "yes()" {
                    "function automatic bit yes(); return 1'b1; endfunction"
                } else {
                    ""
                };
                let predicate = if actual == "0" {
                    format!("!{predicate}")
                } else {
                    predicate.to_owned()
                };
                let body = if procedural {
                    format!("if ({predicate}) return {yes}; else return {no};")
                } else {
                    format!("return {predicate} ? {yes} : {no};")
                };
                let found = systemverilog(&format!(
                    "module leaf; endmodule
                 module top;
                   string s;
                   {helper}
                   function automatic int f({formal}); {local} {body} endfunction
                   localparam DIRECT = f({actual}), A = 0 && f({actual}),
                              B = 1 || f({actual}), C = 0 -> f({actual});
                   if (DIRECT == 1) begin : direct_result leaf u(); end
                   if (A == 0) begin : and_result leaf u(); end
                   if (B == 1) begin : or_result leaf u(); end
                   if (C == 1) begin : implication_result leaf u(); end
                 endmodule"
                ));
                if needs_value {
                    assert!(
                        problems(&found, Severity::Error)
                            .iter()
                            .any(|error| error.contains("`s` is a variable")),
                        "{body}: {}",
                        found.render()
                    );
                    for name in ["DIRECT", "A", "B", "C"] {
                        assert_eq!(top_parameter(&found, name), None, "{body} in {name}");
                    }
                } else {
                    assert!(found.diagnostics.is_empty(), "{body}: {}", found.render());
                }
                for block in [
                    "direct_result",
                    "and_result",
                    "or_result",
                    "implication_result",
                ] {
                    assert_eq!(
                        found.design.find(&format!("top.{block}.u")).is_some(),
                        !needs_value,
                        "{body} in {block}: {}",
                        found.render()
                    );
                }
            }
        }
    }
}

/// A skipped call needs runtime query operands only on its reachable paths.
#[test]
fn skipped_function_bodies_follow_procedural_control_flow() {
    for body in [
        "if (flag) return 1; return $bits(s);",
        "begin if (flag) return 1; end return $bits(s);",
        "case (flag) 1'b1: return 1; default: return $bits(s); endcase",
        "while (!flag) return $bits(s); return 1;",
        "for (int i = 0; i < int'(flag); i++) begin
           if (i == 0) return 1;
         end
         return $bits(s);",
        "bit local_flag; local_flag = flag;
         if (local_flag) return 1; return $bits(s);",
        "flag ^= 1'b1; if (!flag) return 1; return $bits(s);",
        "flag++; return !flag ? 1 : $bits(s);",
        "flag++; return g(!flag);",
    ] {
        let found = systemverilog(&format!(
            "module leaf; endmodule
             module top;
               string s;
               function automatic int g(input bit flag);
                 if (flag) return 1;
                 return $bits(s);
               endfunction
               function automatic int f(input bit flag); {body} endfunction
               localparam HELPER = g(1);
               localparam DIRECT = f(1), A = 0 && f(1), B = 1 || f(1), C = 0 -> f(1);
               localparam BAD = 0 && f(0);
               if (DIRECT == 1) begin : direct_result leaf u(); end
               if (A == 0) begin : and_result leaf u(); end
               if (B == 1) begin : or_result leaf u(); end
               if (C == 1) begin : implication_result leaf u(); end
               if (BAD == 0) begin : bad_result leaf u(); end
             endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{body}: {}", found.render());
        assert!(
            errors[0].contains("`s` is a variable"),
            "{body}: {errors:?}"
        );
        for block in [
            "direct_result",
            "and_result",
            "or_result",
            "implication_result",
        ] {
            assert!(
                found.design.find(&format!("top.{block}.u")).is_some(),
                "{body} in {block}: {}",
                found.render()
            );
        }
        assert_eq!(top_parameter(&found, "BAD"), None, "{body}");
        assert!(found.design.find("top.bad_result.u").is_none(), "{body}");
    }
}

/// Short-circuiting does not require a skipped call to finish a recursive
/// return, including when another arm contains a value-dependent query.
#[test]
fn a_skipped_recursive_return_does_not_run_or_read_the_other_arm() {
    let found = systemverilog(
        "module top; string s;
           function automatic int recurse(input int n);
             return recurse(n);
           endfunction
           function automatic int f(input bit flag);
             if (flag) return recurse(0);
             return $bits(s);
           endfunction
           localparam A = 0 && f(1), B = 1 || f(1), C = 0 -> f(1);
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, value) in [("A", 0), ("B", 1), ("C", 1)] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(value, 1, false))
        );
    }
}

/// A formal that selects the dimension of an array query has no value while
/// the skipped call's declaration is typed. The call's own argument supplies
/// it, so every operand of a short-circuit keeps its generate instance.
#[test]
fn a_skipped_array_query_reads_a_formal_dimension_from_the_call() {
    for (query, value) in [
        ("size", 8),
        ("left", 7),
        ("right", 0),
        ("low", 0),
        ("high", 7),
        ("increment", 1),
    ] {
        for (body, actual) in [
            (format!("return ${query}(data, axis);"), 1),
            (format!("axis++; return ${query}(data, axis);"), 0),
            (
                format!("if (axis > 1) return f(axis - 1); return ${query}(data, axis);"),
                3,
            ),
            (
                format!("if (axis == 0) return {value}; return ${query}(data, axis);"),
                0,
            ),
        ] {
            let found = systemverilog(&format!(
                "module leaf; endmodule
             module top;
               function automatic int f(input int axis);
                 logic [7:0] data;
                 {body}
               endfunction
               localparam D = f({actual}), A = 0 && f({actual}),
                          B = 1 || f({actual}), C = 0 -> f({actual});
               if (D == {value}) begin : direct_result leaf u(); end
               if (A == 0) begin : and_result leaf u(); end
               if (B == 1) begin : or_result leaf u(); end
               if (C == 1) begin : implication_result leaf u(); end
             endmodule"
            ));
            assert!(
                found.diagnostics.is_empty(),
                "{body} with {actual}: {}",
                found.render()
            );
            for block in [
                "direct_result",
                "and_result",
                "or_result",
                "implication_result",
            ] {
                assert!(
                    found.design.find(&format!("top.{block}.u")).is_some(),
                    "{body} with {actual} in {block}: {}",
                    found.render()
                );
            }
        }
    }
}

/// The deferred dimension must be checked with the actual argument even
/// when the surrounding logical operator skips the call (§20.7).
#[test]
fn skipped_array_queries_reject_invalid_bound_dimensions() {
    for query in ["size", "left", "right", "low", "high", "increment"] {
        for (body, actual) in [
            (format!("return ${query}(data, axis);"), 0),
            (format!("return ${query}(data, axis);"), 2),
            (format!("axis++; return ${query}(data, axis);"), 1),
            (
                format!("if (axis > 2) return f(axis - 1); return ${query}(data, axis);"),
                3,
            ),
        ] {
            let found = systemverilog(&format!(
                "module leaf; endmodule
                 module top;
                   function automatic int f(input int axis);
                     logic [7:0] data;
                     {body}
                   endfunction
                   localparam A = 0 && f({actual}), B = 1 || f({actual}), C = 0 -> f({actual});
                   if (A == 0) begin : and_result leaf u(); end
                   if (B == 1) begin : or_result leaf u(); end
                   if (C == 1) begin : implication_result leaf u(); end
                 endmodule"
            ));
            let errors = problems(&found, Severity::Error);
            let message = if actual == 0 {
                "dimension shall be a positive constant"
            } else {
                "has 1 dimension, not 2"
            };
            assert_eq!(
                errors
                    .iter()
                    .filter(|error| error.contains(message))
                    .count(),
                1,
                "{body} with {actual}: {}",
                found.render()
            );
            for (name, block) in [
                ("A", "and_result"),
                ("B", "or_result"),
                ("C", "implication_result"),
            ] {
                assert_eq!(top_parameter(&found, name), None, "{body} in {name}");
                assert!(found.design.find(&format!("top.{block}.u")).is_none());
            }
        }
    }
}

/// A module-level selector has its call arguments in scope even when the
/// logical operator skips the query. Its value must name a dimension (§20.7).
#[test]
fn skipped_module_array_queries_check_function_valued_dimensions() {
    for query in ["size", "left", "right", "low", "high", "increment"] {
        for (axis, diagnostic) in [
            (0, Some("dimension shall be a positive constant")),
            (1, None),
            (2, Some("has 1 dimension, not 2")),
        ] {
            let found = systemverilog(&format!(
                "module leaf; endmodule
                 module top;
                   logic [7:0] data;
                   function automatic int dim(); return {axis}; endfunction
                   localparam A = 0 && ${query}(data, dim()),
                              B = 1 || ${query}(data, dim()),
                              C = 0 -> ${query}(data, dim());
                   if (A == 0) begin : and_result leaf u(); end
                   if (B == 1) begin : or_result leaf u(); end
                   if (C == 1) begin : implication_result leaf u(); end
                 endmodule"
            ));
            let errors = problems(&found, Severity::Error);
            if let Some(message) = diagnostic {
                assert_eq!(errors.len(), 3, "{query}({axis}): {}", found.render());
                assert!(
                    errors.iter().all(|error| error.contains(message)),
                    "{errors:?}"
                );
            } else {
                assert!(errors.is_empty(), "{query}({axis}): {}", found.render());
            }
            for (parameter, block) in [
                ("A", "and_result"),
                ("B", "or_result"),
                ("C", "implication_result"),
            ] {
                assert_eq!(
                    top_parameter(&found, parameter).is_some(),
                    diagnostic.is_none()
                );
                assert_eq!(
                    found.design.find(&format!("top.{block}.u")).is_some(),
                    diagnostic.is_none(),
                    "{query}({axis}) in {block}"
                );
            }
        }
    }

    // Only the selected conditional arm needs the query's value. The
    // fixed-width operand of $bits only needs its type.
    let found = systemverilog(
        "module top;
           logic [7:0] data;
           string s;
           function automatic int dim(); return 2; endfunction
           function automatic bit pick(); return 1; endfunction
           localparam T = 0 && $bits($size(data, dim())),
                      U = 0 && (pick() ? 1 : $size(data, dim())),
                      V = 0 && (pick() ? $size(data, dim()) : 1),
                      S = 0 && $size(s, dim());
         endmodule",
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 2, "{}", found.render());
    assert!(
        errors
            .iter()
            .all(|error| error.contains("has 1 dimension, not 2")),
        "{errors:?}"
    );
    assert!(top_parameter(&found, "T").is_some());
    assert!(top_parameter(&found, "U").is_some());
    assert_eq!(top_parameter(&found, "V"), None);
    assert_eq!(top_parameter(&found, "S"), None);
}

/// A recursive call can reach a query through a helper. The query's value
/// read remains required even when the enclosing operator skips the call.
#[test]
fn skipped_recursive_calls_check_runtime_queries_in_helpers() {
    for (query, legal) in [
        ("$bits(s)", false),
        ("$size(s)", false),
        ("$high(s)", false),
        ("$left(s)", false),
        ("8", true),
    ] {
        for (wrapper, call) in [
            ("", "f"),
            (
                "function automatic int w(input int n); return f(n); endfunction",
                "w",
            ),
        ] {
            let found = systemverilog(&format!(
                "module leaf; endmodule
                 module top;
                   string s;
                   function automatic int width_of_s(); return {query}; endfunction
                   function automatic int f(input int n);
                     if (n == 0) return width_of_s();
                     return f(n - 1);
                   endfunction
                   {wrapper}
                   localparam A = 0 && {call}(1), B = 1 || {call}(1), C = 0 -> {call}(1);
                   if (A == 0) begin : and_result leaf u(); end
                   if (B == 1) begin : or_result leaf u(); end
                   if (C == 1) begin : implication_result leaf u(); end
                 endmodule"
            ));
            let errors = problems(&found, Severity::Error);
            assert_eq!(
                errors.len(),
                if legal { 0 } else { 1 },
                "{query} in {call}: {}",
                found.render()
            );
            assert!(errors
                .iter()
                .all(|error| error.contains("`s` is a variable")));
            for block in ["and_result", "or_result", "implication_result"] {
                assert_eq!(
                    found.design.find(&format!("top.{block}.u")).is_some(),
                    legal,
                    "{query} in {call}: {}",
                    found.render()
                );
            }
        }
    }
}

/// A terminating recursive call is not endless: the same declaration with
/// other argument values may reach a return that reads nothing. The branch
/// that reads a string is diagnosed only when a call selects it.
#[test]
fn a_skipped_terminating_recursion_does_not_read_the_other_arm() {
    for (helper, call) in [
        ("", "f"),
        (
            "function automatic int w(input int n); return f(n) + 0; endfunction",
            "w",
        ),
    ] {
        let found = systemverilog(&format!(
            "module leaf; endmodule
             module top;
               string s;
               function automatic int f(input int n);
                 if (n < 0) return $bits(s);
                 if (n == 0) return 1;
                 return f(n - 1);
               endfunction
               {helper}
               localparam D = {call}(1), A = 0 && {call}(1), B = 1 || {call}(1),
                          C = 0 -> {call}(1);
               localparam BAD = 0 && {call}(-1);
               if (D == 1) begin : direct_result leaf u(); end
               if (A == 0) begin : and_result leaf u(); end
               if (B == 1) begin : or_result leaf u(); end
               if (C == 1) begin : implication_result leaf u(); end
               if (BAD == 0) begin : bad_result leaf u(); end
             endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{call}: {}", found.render());
        assert!(
            errors[0].contains("`s` is a variable"),
            "{call}: {errors:?}"
        );
        for block in [
            "direct_result",
            "and_result",
            "or_result",
            "implication_result",
        ] {
            assert!(
                found.design.find(&format!("top.{block}.u")).is_some(),
                "{call} in {block}: {}",
                found.render()
            );
        }
        assert_eq!(top_parameter(&found, "BAD"), None, "{call}");
        assert!(found.design.find("top.bad_result.u").is_none(), "{call}");
    }
}

/// Two calls of the same function can require different reads, including
/// when an enclosing call supplies the argument.
#[test]
fn skipped_nested_calls_check_each_invocations_arguments() {
    let found = systemverilog(
        "module leaf; endmodule
         module top;
           string s;
           function automatic int f(input bit flag);
             int result;
             result = 1;
             return flag ? result : $bits(s);
           endfunction
           function automatic int g(input bit flag);
             return f(flag);
           endfunction
           function automatic int h(input bit flag);
             return flag ? 1 : g(0);
           endfunction
           localparam GOOD = 0 && (g(1) + g(1) + h(1));
           localparam BAD = 0 && (g(1) + g(0));
           if (GOOD == 0) begin : good leaf u(); end
           if (BAD == 0) begin : bad leaf u(); end
         endmodule",
    );
    assert!(
        found.design.find("top.good.u").is_some(),
        "{}",
        found.render()
    );
    assert!(
        found.design.find("top.bad.u").is_none(),
        "{}",
        found.render()
    );
    assert_eq!(top_parameter(&found, "BAD"), None, "{}", found.render());
    assert_eq!(
        problems(&found, Severity::Error)
            .iter()
            .filter(|error| error.contains("`s` is a variable"))
            .count(),
        1,
        "{}",
        found.render()
    );
}

#[test]
fn an_untaken_constant_call_checks_its_type_without_running_its_body() {
    const DECLARATIONS: &str = "localparam bit [7:0] A = 8'h5a, B = 8'ha5;
        localparam bit Y = 1;
        function automatic int tally(input int n);
          if (n == 0) return 0;
          return 1 + tally(n-1);
        endfunction";
    let found = systemverilog(&format!(
        "module top; {DECLARATIONS}
           localparam L = {{Y ? A : tally(64), B}}[40+:8];
           localparam R = {{!Y ? tally(64) : A, B}}[40+:8];
           localparam Nested = {{Y ? A : {{tally(64)}}, B}}[39:32];
           localparam real Math = Y ? 2.0 : $sqrt(tally(64));
           localparam real Conversion = Y ? 2.0 : $itor(tally(64));
           localparam Dimension = Y ? 7 : $size(A, tally(64));
           localparam W = Y ? A : {{tally(2){{A}}}};
           function automatic int inner(input int n); return tally(n); endfunction
           localparam S = Y ? -8'sd1 : tally(inner(64));
           localparam Count = Y ? 7 : $countones(tally(64)), Flag = Y ? 1'b1 : $onehot0(tally(64));
           wire [(Y ? 3 : tally(64)):0] data;
         endmodule"
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["L", "R", "Nested"] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(0, 8, false)),
            "{name}"
        );
    }
    for name in ["Math", "Conversion"] {
        assert_eq!(top_parameter(&found, name), Some(Const::Real(2.0)));
    }
    assert_eq!(
        top_parameter(&found, "Dimension"),
        Some(Const::int(7, 32, true))
    );
    assert_eq!(
        top_parameter(&found, "W"),
        Some(Const::int(0x5a, 16, false))
    );
    assert_eq!(
        top_parameter(&found, "S"),
        Some(Const::int(u32::MAX.into(), 32, true))
    );
    // A bit-vector query is checked there too, and its operand not run (#522).
    assert_eq!(
        top_parameter(&found, "Count"),
        Some(Const::int(7, 32, true))
    );
    assert_eq!(top_parameter(&found, "Flag"), Some(Const::int(1, 1, false)));

    for (expr, message) in [
        ("Y ? A : tally(1, 2)", "takes at most 1 argument"),
        ("Y ? A : tally(missing)", "`missing` is not a name"),
        ("Y ? A : $sqrt(tally(1, 2))", "takes at most 1 argument"),
        (
            "Y ? A : $countones(tally(1, 2))",
            "takes at most 1 argument",
        ),
        (
            "Y ? A : $countbits(tally(64))",
            "takes a value and one or more control bits",
        ),
        (
            "Y ? A : $size(A, $itor(1))",
            "the dimension shall be a positive constant",
        ),
        ("Y ? tally(64) : A", "deeper than 64 levels"),
        ("1'bx ? A : tally(64)", "deeper than 64 levels"),
    ] {
        let found = systemverilog(&format!(
            "module top; {DECLARATIONS} localparam P = {expr}; endmodule"
        ));
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| error.contains(message)),
            "{expr}: {}",
            found.render()
        );
    }

    let found = systemverilog(
        "module top;
           function automatic int timed(); #1 return 0; endfunction
           localparam P = 1 ? 42 : timed();
         endmodule",
    );
    assert!(
        problems(&found, Severity::Error)
            .iter()
            .any(|error| error.contains("a timing control in a constant function")),
        "{}",
        found.render()
    );
}

#[test]
fn an_untaken_constant_call_checks_referenced_function_bodies() {
    for expression in ["1 ? 42 : outer_fn()", "0 ? outer_fn() : 42"] {
        let found = systemverilog(&format!(
            "module top;
               function automatic int inner(); return 7; endfunction
               function automatic int outer_fn(); return inner(); endfunction
               localparam P = {expression};
             endmodule"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{expression}: {}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "P"), Some(Const::int(42, 32, true)));
    }

    let found = systemverilog(
        "module top;
           function automatic int dead(); return 7; endfunction
           function automatic int outer_fn(); if (0) return dead(); return 5; endfunction
           localparam P = 1 ? 42 : outer_fn();
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "P"), Some(Const::int(42, 32, true)));

    let found = systemverilog(
        "module top;
           function automatic int first(); return second(); endfunction
           function automatic int second(); return first(); endfunction
           localparam P = 1 ? 42 : first();
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "P"), Some(Const::int(42, 32, true)));

    let found = systemverilog(
        "module top;
           function automatic int inner(); #1 return 7; endfunction
           function automatic int outer_fn(); return inner(); endfunction
           localparam P = 1 ? 42 : outer_fn();
         endmodule",
    );
    assert!(
        problems(&found, Severity::Error)
            .iter()
            .any(|error| error.contains("a timing control in a constant function")),
        "{}",
        found.render()
    );
}

/// A `new` in a body a call does not run is typed against the left-hand side
/// it is assigned to (IEEE 1800-2017 §7.5.1), as it is when the call runs.
#[test]
fn an_untaken_constant_call_types_a_new_against_its_target() {
    use iapyx::typing::{Binding, Diagnostics, MapScope, Value};

    let target = "`new` gives a dynamic array its elements";
    let size = "`real` is not an integer";
    for (body, error) in [
        ("int x; x = new[2];", Some(target)),
        ("int x[]; begin int x; x = new[2]; end", Some(target)),
        ("begin int x = new[2]; end", Some(target)),
        ("int d[]; begin real n; d = new[n]; end", Some(size)),
        (
            "int d[]; for (real n = 0; n < 1; n++) d = new[n];",
            Some(size),
        ),
        ("int x; begin int x[] = new[2]; x = (new[3]); end", None),
        ("real n; int d[]; begin int n; d = new[n]; end", None),
        (
            "real n; int d[]; begin int n; d = new[n]; end d = new[n];",
            Some(size),
        ),
        ("real i; int d[], a[2]; foreach (a[i]) d = new[i];", None),
        ("int d[]; while (1) d = new[40000000];", None),
    ] {
        let source = format!(
            "module top; function automatic int f(); {body} return 5; endfunction
             localparam int P = 0 ? f() : 7; endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("top.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in typing::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let value = scope
            .get("P")
            .and_then(Binding::value)
            .and_then(Value::to_i128);
        let found = systemverilog(&source);
        if let Some(error) = error {
            assert_eq!(value, None, "{body}");
            assert!(
                diagnostics.messages().iter().any(|m| m.contains(error)),
                "{body}: {diagnostics:?}"
            );
            assert!(
                problems(&found, Severity::Error)
                    .iter()
                    .any(|m| m.contains(error)),
                "{body}: {}",
                found.render()
            );
        } else {
            assert!(diagnostics.is_empty(), "{body}: {diagnostics:?}");
            assert_eq!(value, Some(7), "{body}");
            assert!(found.diagnostics.is_empty(), "{body}: {}", found.render());
            assert_eq!(top_parameter(&found, "P"), Some(Const::int(7, 32, true)));
        }
    }
}

/// A `new` in a body that an `if` statement skips is typed against its
/// target, as it is in the operand a `?:` skips (IEEE 1800-2017 §7.5.1),
/// and the skipped function does not run.
#[test]
fn an_untaken_if_arm_types_a_new_in_the_call_it_skips() {
    use iapyx::typing::{Binding, Diagnostics, MapScope, Value};

    let target = "`new` gives a dynamic array its elements";
    for (statements, error) in [
        ("if (take) return f(); return 7;", true),
        ("if (take) return 3; else return f();", true),
        ("return take ? f() : 7;", true),
        // A valid body that would never finish if it ran.
        ("if (take) return g(); return 7;", false),
    ] {
        let source = format!(
            "module top;
               function automatic int f(); int x; x = new[2]; return 5; endfunction
               function automatic int g(); while (1) ; return 5; endfunction
               function automatic int choose(input int take); {statements} endfunction
               localparam int R = choose({argument});
             endmodule",
            argument = if statements.contains("else") { 1 } else { 0 }
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("top.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in typing::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let value = scope
            .get("R")
            .and_then(Binding::value)
            .and_then(Value::to_i128);
        if error {
            assert_eq!(value, None, "{statements}");
            assert!(
                diagnostics.messages().iter().any(|m| m.contains(target)),
                "{statements}: {diagnostics:?}"
            );
        } else {
            assert_eq!(value, Some(7), "{statements}");
            assert!(diagnostics.is_empty(), "{statements}: {diagnostics:?}");
        }
    }
}

/// A mathematical function or a conversion in an arm a known condition
/// leaves is checked as a constant call is: a function it reaches is checked
/// without running, and the skipped arguments are typed without a value.
/// A selected arm still requires constant arguments (IEEE 1800-2017 §11.4.11, §20.6, §20.8).
#[test]
fn a_conditional_with_a_mathematical_function_or_conversion_checks_calls_and_selected_arguments() {
    // A function no call reaches is not elaborated, so each case declares
    // only the functions it names.
    let declarations = |arm: &str| {
        let mut text = String::from(
            "int runtime_signal; localparam string S = \"abc\"; localparam [1:0] N = 2'b10;",
        );
        if arm.contains("plain()") {
            text += " function automatic int plain(); return 3; endfunction";
        }
        if arm.contains("timed()") {
            text += " function automatic int timed(); #1 return 3; endfunction";
        }
        text
    };
    for call in ["$rtoi", "$itor", "$sqrt", "$ln", "$bitstoreal"] {
        for arm in [
            format!("1 ? 42 : {call}(plain())"),
            format!("0 ? {call}(plain()) : 42"),
            format!("1 ? 42 : {call}($bits(runtime_signal))"),
            format!("1 ? 42 : {call}(S[$bits(runtime_signal)])"),
            format!("1 ? 42 : {call}(runtime_signal)"),
            format!("0 ? {call}(runtime_signal) : 42"),
            format!("1 ? 42 : {call}(S[N[runtime_signal]])"),
            format!("1 ? 42 : {call}($time)"),
        ] {
            let found = systemverilog(&format!(
                "module top; {} localparam P = {arm}; endmodule",
                declarations(&arm)
            ));
            assert!(found.diagnostics.is_empty(), "{arm}: {}", found.render());
            // Only `$rtoi` gives an integer; the conditional of an integer and a real is a real.
            let expected = if call == "$rtoi" {
                Const::int(42, 32, true)
            } else {
                Const::Real(42.0)
            };
            assert_eq!(top_parameter(&found, "P"), Some(expected), "{arm}");
        }
        for (arm, message) in [
            (
                format!("1 ? 42 : {call}(timed())"),
                "a timing control in a constant function",
            ),
            (
                format!("0 ? 42 : {call}(runtime_signal)"),
                "`runtime_signal` is a variable",
            ),
            (
                format!("1 ? {call}(runtime_signal) : 42"),
                "`runtime_signal` is a variable",
            ),
            (
                format!("0 ? 42 : {call}(S[N[runtime_signal]])"),
                "`runtime_signal` is a variable",
            ),
            (
                format!("0 ? 42 : {call}($time)"),
                "`$time` is not a constant system function",
            ),
        ] {
            let found = systemverilog(&format!(
                "module top; {} localparam P = {arm}; endmodule",
                declarations(&arm)
            ));
            assert!(
                problems(&found, Severity::Error)
                    .iter()
                    .any(|error| error.contains(message)),
                "{arm}: {}",
                found.render()
            );
        }
    }
}

/// An arm a known condition leaves is typed and not evaluated (IEEE 1800-2017
/// §11.4.11): a call in it is typed, its arguments need no constant value,
/// and the bodies it references are checked without being run. Verilator
/// 5.054 reads `1 ? 42 : id(runtime_signal)` so; Icarus Verilog 13.0 rejects
/// a variable anywhere in a constant expression. The system function a
/// referenced body calls is still checked as the call that runs it checks
/// it (§5.6.3).
#[test]
fn an_untaken_constant_call_is_typed_and_its_arguments_need_no_value() {
    const DECLARATIONS: &str = "int runtime_signal;
        function automatic int id(input int a); return a; endfunction";
    for expression in [
        "id(runtime_signal)",
        "id(id(runtime_signal))",
        "id(runtime_signal + 1)",
        "id(.a(runtime_signal))",
        "id($random())",
        "id($time)",
        "id(with_default())",
    ] {
        let with_default = expression.contains("with_default");
        let found = systemverilog(&format!(
            "module top; {DECLARATIONS}{} localparam P = 1 ? 42 : {expression}; endmodule",
            if with_default {
                " function automatic int with_default(input int a = runtime_signal); return \
                 a; endfunction"
            } else {
                ""
            }
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{expression}: {}",
            found.render()
        );
        assert_eq!(
            top_parameter(&found, "P"),
            Some(Const::int(42, 32, true)),
            "{expression}"
        );
    }

    // A call whose default argument reads a variable.
    let found = systemverilog(
        "module top; int runtime_signal;
           function automatic int with_default(input int a = runtime_signal); return a; \
           endfunction
           localparam P = 1 ? 42 : with_default();
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "P"), Some(Const::int(42, 32, true)));

    let found = systemverilog(
        "module top;
           function automatic int with_bad_system(); return $CLOG2(8); endfunction
           localparam P = 1 ? 42 : with_bad_system();
         endmodule",
    );
    assert!(
        problems(&found, Severity::Error).iter().any(
            |error| error.contains("`$CLOG2` is not a system function; did you mean `$clog2`?")
        ),
        "{}",
        found.render()
    );

    let found = systemverilog(&format!(
        "module top; {DECLARATIONS}
           function automatic int helper(); return 7; endfunction
           function automatic int with_default(input int a = helper()); return a; endfunction
           localparam P = 1 ? 42 : id($bits(runtime_signal));
           localparam Q = 0 ? id($bits(id(runtime_signal))) : 42;
           localparam R = 1 ? 42 : id($bits($time));
           localparam S = 1 ? 42 : with_default();
         endmodule"
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["P", "Q", "R", "S"] {
        assert_eq!(top_parameter(&found, name), Some(Const::int(42, 32, true)));
    }
}

/// A concatenation in the branch of a conditional that a known condition
/// leaves is typed and not evaluated (IEEE 1800-2017 §11.4.11), as a call
/// in that branch is: a function it calls does not run, and it gives the
/// initial value of its type. The width of both arms is still the
/// conditional's, so a result beside a 40-bit branch is 40 bits wide. The
/// branch is still read: a name it does not declare and an operand a
/// concatenation shall not take are reported there.
#[test]
fn a_concatenation_in_an_untaken_branch_is_typed_and_not_evaluated() {
    const DECLARATIONS: &str = "localparam bit [7:0] A = 8'h5a, B = 8'ha5;
        localparam bit Y = 1'b1, N = 1'b0;
        function automatic int spin(input int n);
          while (1) ;
          return n;
        endfunction";
    let found = systemverilog(&format!(
        "module top; {DECLARATIONS}
           localparam L = Y ? A : {{spin(1), B}};
           localparam R = N ? {{spin(1), B}} : A;
           localparam S = Y ? A : {{ {{spin(1), B}} }}[24:17];
           localparam W = Y ? 16'h1234 : {{spin(1), B}};
         endmodule"
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, width, value) in [
        ("L", 40, 0x5a),
        ("R", 40, 0x5a),
        ("S", 8, 0x5a),
        ("W", 40, 0x1234),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(value, width, false)),
            "{name}"
        );
    }

    for (expression, message) in [
        (
            "Y ? A : {spin(1), missing}",
            "`missing` is not a name this scope knows",
        ),
        (
            "Y ? A : {1.5, B}",
            "an operand of a concatenation shall be integral, and this is a real",
        ),
    ] {
        let found = systemverilog(&format!(
            "module top; {DECLARATIONS} localparam P = {expression}; endmodule"
        ));
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| error.contains(message)),
            "{expression}: {}",
            found.render()
        );
    }
}

/// An untyped parameter has the type of its final value (IEEE 1364-2005
/// §3.11; IEEE 1800-2017 §6.20.2), and a select of it reads in that type
/// (§11.5.1, §6.11.2), as the typing layer's evaluator reads it (#515): a
/// value whose type is
/// two-state, a `bit` vector, `int` or another integer atom type, gives it a
/// two-state type when the value holds no unknown bit, so a select outside
/// its range reads `0`; a number literal is of a four-state type (§5.7), and
/// so is a value computed with one; and a value that holds an unknown bit
/// gives it a four-state type, which keeps the `x`, as Icarus Verilog 13.0
/// and Verilator 5.054 keep it in an untyped parameter. A default, an
/// override, a `defparam` and a specparam read the same way. The typing layer
/// reads these initializers in
/// `tests/typing_sv.rs::an_untyped_parameter_takes_a_two_state_type_only_from_a_known_value`.
#[test]
fn an_untyped_parameter_takes_the_state_of_its_value_in_elaboration() {
    for (expression, select, expected) in [
        ("A + B", "[9]", "0"),
        ("A", "[9]", "0"),
        ("{A, B}", "[16]", "0"),
        ("{A + 8'd0, B}", "[16]", "0"),
        ("{2{A + 8'd0}}", "[16]", "0"),
        ("{(A / ZERO) & ZERO, B}", "[16]", "0"),
        ("$signed(A + 8'd0)", "[9]", "x"),
        ("$unsigned(A + 8'd0)", "[9]", "x"),
        ("A ? B : A", "[9]", "0"),
        ("Y ? A : (A / 8'd0)", "[9]", "0"),
        ("Y ? A + 8'd0 : B", "[9]", "0"),
        ("A == B", "[2]", "0"),
        ("$bits(X)", "[40]", "0"),
        ("8'h5A", "[9]", "x"),
        ("A + 8'd0", "[9]", "x"),
        ("A / 8'd0", "[9]", "x"),
        ("A / ZERO", "[9]", "x"),
        ("$clog2(X)", "[40]", "x"),
        ("Y ? A : C", "[9]", "x"),
    ] {
        let found = systemverilog(&format!(
            "module top;
                localparam bit [7:0] A = 8'h5a, B = 8'ha5, ZERO = 0;
                localparam logic [7:0] C = 8'h5a, X = 8'hx0;
                localparam bit Y = 1'b1;
                localparam P = {expression};
                localparam Q = P{select};
              endmodule"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "localparam P = {expression}; P{select}: {}",
            found.render()
        );
        let Some(Const::Int { value, .. }) = top_parameter(&found, "Q") else {
            panic!("expected an integral parameter for `P{select}` of `{expression}`")
        };
        assert_eq!(
            value,
            Vec4::parse(expected).unwrap(),
            "localparam P = {expression}; P{select}"
        );
    }
    // The unknown bits stay in the parameter, in its width and with its
    // signedness.
    let found = systemverilog(
        "module top;
           localparam bit [7:0] A = 8'h5a, B = 8'ha5, ZERO = 0;
           localparam logic [7:0] X = 8'hx0;
           localparam Q = A / ZERO, N = $clog2(X), K = $clog2(8), S = A + B;
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let unknown = |width: u32, signed: bool| Const::Int {
        value: Vec4::filled(width, Bit::X),
        signed,
    };
    for (name, value) in [
        ("Q", unknown(8, false)),
        ("N", unknown(32, true)),
        ("K", Const::int(3, 32, true)),
        ("S", Const::int(0xFF, 8, false)),
    ] {
        assert_eq!(top_parameter(&found, name), Some(value), "{name}");
    }
    // An override and a `defparam` give the parameter its type too.
    let found = systemverilog(
        "module leaf; parameter P = 1; localparam R = P[9]; endmodule
         module top;
           localparam bit [7:0] A = 8'h5a, B = 8'ha5;
           leaf #(.P(A + B)) u0();
           leaf #(.P(A + 8'd0)) u1();
           leaf u2();
           defparam u2.P = A + B;
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (instance, expected) in [("u0", "0"), ("u1", "x"), ("u2", "0")] {
        match &found
            .design
            .object(object(&found, &format!("top.{instance}.R")))
            .kind
        {
            ObjKind::Param {
                value: Some(Const::Int { value, .. }),
                ..
            } => assert_eq!(*value, Vec4::parse(expected).unwrap(), "{instance}"),
            other => panic!("`top.{instance}.R` is {other:?}"),
        }
    }
    // A specparam of no written type reads the same.
    let found = systemverilog(
        "module top(input a, output wire y, y2);
           localparam bit [7:0] A = 8'h5a, B = 8'ha5;
           localparam logic [7:0] X = 8'hx0;
           specparam SP = A + B, ST = SP[9];
           specparam SN = $clog2(X), SM = SN[40];
           wire w;
           assign #ST w = a;
           assign y = w;
           buf #(SM) g (y2, a);
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [("ST", "0"), ("SM", "x")] {
        match &found
            .design
            .object(object(&found, &format!("top.{name}")))
            .kind
        {
            ObjKind::Specparam {
                value: Some(Const::Int { value, .. }),
                ..
            } => assert_eq!(*value, Vec4::parse(expected).unwrap(), "{name}"),
            other => panic!("`top.{name}` is {other:?}"),
        }
    }
}

#[test]
fn the_top_modules_are_the_modules_nothing_instantiates() {
    let text = concat!(
        "module top; leaf u1(); mid u2(); endmodule\n",
        "module mid; leaf u3(); endmodule\n",
        "module leaf; wire w; endmodule\n",
    );
    let unit = SourceUnit::file("top.v", Arc::from(text));
    let found = elaborate(vec![SourceFile::with_source(parse(text), unit)], None);
    assert!(!found.has_errors(), "{}", found.render());
    let design = &found.design;
    fn paths(design: &iapyx::design::Design, top: iapyx::design::InstanceId) -> Vec<String> {
        let mut found = vec![design.instance_path(top)];
        for child in design.children(top).iter().copied() {
            found.extend(paths(design, child));
        }
        found
    }
    assert_eq!(design.roots(), [instance(&found, "top")]);
    assert_eq!(
        paths(design, design.roots()[0]),
        ["top", "top.u1", "top.u2", "top.u2.u3"]
    );

    let unit = SourceUnit::file("top.v", Arc::from(text));
    let named = elaborate(
        vec![SourceFile::with_source(parse(text), unit)],
        Some("mid"),
    );
    assert!(!named.has_errors(), "{}", named.render());
    assert_eq!(named.design.roots(), [instance(&named, "mid")]);
    assert_eq!(names(&named, "mid"), Vec::<String>::new());
    assert_eq!(names(&named, "mid.u3"), ["w"]);

    let unit = SourceUnit::file("top.v", Arc::from(text));
    let missing = elaborate(
        vec![SourceFile::with_source(parse(text), unit)],
        Some("none"),
    );
    assert!(missing.design.roots().is_empty());
    assert!(missing.design.instances().is_empty());
    assert_eq!(
        problems(&missing, Severity::Error),
        ["<design>: no module named `none` to elaborate".to_owned()]
    );
    assert_eq!(
        lines(&missing),
        ["<design>: error: no module named `none` to elaborate".to_owned()]
    );
}

#[test]
fn a_self_instantiation_does_not_remove_a_module_from_the_tops_which_keep_their_source_order() {
    fn tops(found: &Elaborated) -> Vec<String> {
        found
            .design
            .roots()
            .iter()
            .map(|root| found.design.instance_path(*root))
            .collect()
    }
    fn children(found: &Elaborated, path: &str) -> Vec<String> {
        found
            .design
            .children(instance(found, path))
            .iter()
            .map(|child| found.design.instance_path(*child))
            .collect()
    }

    let found = plain(concat!(
        "module z; leaf u(); endmodule\n",
        "module s; leaf v(); s u(); endmodule\n",
        "module a; wire w; endmodule\n",
        "module leaf; wire w; endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.v:2:23: the module `s` instantiates itself".to_owned()]
    );
    assert_eq!(tops(&found), ["z", "s", "a"]);
    assert_eq!(children(&found, "s"), ["s.v"]);

    let found = plain(concat!(
        "module top; s u(); endmodule\n",
        "module s; wire w; s u(); endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.v:2:21: the module `s` instantiates itself".to_owned()]
    );
    assert_eq!(tops(&found), ["top"]);
    assert_eq!(children(&found, "top"), ["top.u"]);
    assert_eq!(names(&found, "top.u"), ["w"]);
}

#[test]
fn an_instance_tree_that_loops_a_module_that_is_missing_or_a_design_without_modules_is_reported() {
    let looping = plain(concat!(
        "module a; wire w; top u(w); endmodule\n",
        "module top; wire w; a u(w); endmodule\n",
    ));
    assert_eq!(
        problems(&looping, Severity::Error),
        [
            "<design>: every module is instantiated, so the design has no top-level module"
                .to_owned()
        ]
    );
    let unit = SourceUnit::file("top.v", Arc::from("module a; wire w; a u(); endmodule\n"));
    let self_reference = elaborate(
        vec![SourceFile::with_source(
            parse("module a; wire w; a u(); endmodule\n"),
            unit,
        )],
        Some("a"),
    );
    assert_eq!(
        problems(&self_reference, Severity::Error),
        ["top.v:1:21: the module `a` instantiates itself".to_owned()]
    );
    assert_eq!(self_reference.design.roots().len(), 1);
    assert!(self_reference
        .design
        .children(self_reference.design.roots()[0])
        .is_empty());

    let found = plain(concat!(
        "module top; x u(); endmodule\n",
        "module m; wire w; endmodule\n",
        "module m; wire w; endmodule\n",
        "module top; endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert!(has(&errors, "top.v:1:13: the design defines no module `x`"));
    assert!(has(&errors, "top.v:3:1: the module `m` is defined twice"));
    assert!(has(&errors, "top.v:4:1: the module `top` is defined twice"));
    assert_eq!(
        lines(&found)
            .iter()
            .filter(|line| line.contains("note: it was defined here"))
            .count(),
        2
    );
    assert_eq!(
        found
            .design
            .defs()
            .iter()
            .filter(|def| def.name == "m")
            .count(),
        1
    );

    let empty = plain("");
    assert_eq!(
        problems(&empty, Severity::Error),
        ["<design>: the design declares no module".to_owned()]
    );
}

#[test]
fn a_parse_error_is_passed_on_with_its_position() {
    let found = plain("module top(wire endmodule\n");
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.v:1:12: expected a port, found `wire`".to_owned()]
    );
    assert!(found
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == Code::Syntax));
    assert_eq!(found.design.roots().len(), 1);
}

// ---- what elaboration does not read yet ------------------------------------

#[test]
fn the_data_types_of_ieee_1800_are_read_and_the_rest_is_reported() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  logic [3:0] a; bit [7:0] b; byte c; shortint d; int e; longint f;\n",
        "  integer g; time t; real r; shortreal s; realtime rt; string str;\n",
        "  int unsigned ui; logic signed [7:0] sx;\n",
        "  logic [3:0][7:0] pk [0:3][2:0];\n",
        "  wire w; trireg (small) tr; wire #(1) late; supply0 gnd; wand wd;\n",
        "  uwire uw;\n",
        "  const int ci = 0; int q[$]; int da[]; int aa[int];\n",
        "  struct packed {logic x;} st; enum {A, B} en; typedef int t;\n",
        "endmodule\n",
    ));
    let design = &found.design;
    let ty = |path: &str| {
        design
            .r#type(design.object(object(&found, path)).ty)
            .clone()
    };
    assert_eq!(ty("top.a").to_string(), "logic [3:0]");
    assert_eq!(
        (ty("top.b").element, ty("top.b").width()),
        (Element::Bit, Some(8))
    );
    for (path, element) in [
        ("top.c", Element::Byte),
        ("top.d", Element::ShortInt),
        ("top.e", Element::Int),
        ("top.f", Element::LongInt),
        ("top.g", Element::Integer),
        ("top.t", Element::Time),
        ("top.r", Element::Real),
        ("top.s", Element::ShortReal),
        ("top.rt", Element::RealTime),
        ("top.str", Element::String),
    ] {
        assert_eq!(ty(path).element, element, "{path}");
        assert_eq!(ty(path).signed, element.is_signed_by_default(), "{path}");
    }
    assert!(!ty("top.ui").signed);
    assert!(ty("top.sx").signed);
    assert_eq!(ty("top.pk").width(), Some(32));
    assert_eq!(ty("top.pk").elements(), Some(12));
    let tr = design.object(object(&found, "top.tr"));
    assert_eq!(tr.kind, ObjKind::Net(NetType::Trireg));
    let props = tr.net.as_ref().expect("trireg has charge");
    assert_eq!(props.charge, Some(iapyx::design::Charge::Small));
    let late = design.object(object(&found, "top.late"));
    let props = late.net.as_ref().expect("a net delay");
    assert_eq!(
        props.delay.as_ref().map(|delay| delay.values.len()),
        Some(1)
    );
    assert_eq!(
        design.object(object(&found, "top.gnd")).kind,
        ObjKind::Net(NetType::Supply0)
    );
    assert_eq!(
        design.object(object(&found, "top.wd")).kind,
        ObjKind::Net(NetType::Wand)
    );
    assert_eq!(
        design.object(object(&found, "top.uw")).kind,
        ObjKind::Net(NetType::Uwire)
    );
    assert_eq!(design.object(object(&found, "top.w")).port, None);

    let errors = problems(&found, Severity::Error);
    for wanted in [
        "top.sv:8:3: a const variable",
        "top.sv:8:26: a queue",
        "top.sv:8:37: a dynamic array",
        "top.sv:8:47: an associative array",
        "top.sv:9:3: a struct, an enum",
        "top.sv:9:32: a struct, an enum",
        "top.sv:9:48: a typedef",
    ] {
        assert!(has(&errors, wanted), "wanted {wanted:?} in {errors:#?}");
    }
    let mut sections: Vec<&str> = found.unsupported().map(Section::id).collect();
    sections.sort();
    sections.dedup();
    assert_eq!(sections, ["aggregate_types", "dynamic_arrays"]);
    assert_eq!(found.design.unread().len(), 7);
    assert!(!found.design.is_complete());
}

/// An operator assignment and an increment or a decrement, as statements,
/// stand for blocking assignments (IEEE 1800 §11.4.1): `a op= b` for
/// `a = a op b`, and `++a`, `a++`, `--a` and `a--` for `a = a + 1` and
/// `a = a - 1`. Each form of the left column lowers to the tree of the
/// statement beside it, which is written out.
#[test]
fn operator_assignments_and_increments_lower_to_the_assignments_they_stand_for() {
    let forms = [
        ("x += y * 2;", "x = x + y * 2;"),
        ("x -= y;", "x = x - y;"),
        ("x *= y;", "x = x * y;"),
        ("x /= y;", "x = x / y;"),
        ("x %= 3;", "x = x % 3;"),
        ("x &= y;", "x = x & y;"),
        ("x |= y;", "x = x | y;"),
        ("x ^= y;", "x = x ^ y;"),
        ("x <<= 2;", "x = x << 2;"),
        ("x >>= 2;", "x = x >> 2;"),
        ("x <<= y;", "x = x << y;"),
        ("x >>>= y;", "x = x >>> y;"),
        ("x <<<= y;", "x = x <<< y;"),
        ("++x;", "x = x + 1;"),
        ("x++;", "x = x + 1;"),
        ("--x;", "x = x - 1;"),
        ("x--;", "x = x - 1;"),
        ("v[3:0] += 1;", "v[3:0] = v[3:0] + 1;"),
        ("v[i]++;", "v[i] = v[i] + 1;"),
        ("--v[i + 1];", "v[i + 1] = v[i + 1] - 1;"),
        ("{a, b} += 1;", "{a, b} = {a, b} + 1;"),
    ];
    let lowered = |statement: &str| {
        let found = systemverilog(&format!(
            "module top;\n  int x, y, i;\n  logic [7:0] v, a, b;\n  initial begin {statement} end\nendmodule\n"
        ));
        assert!(!found.has_errors(), "{statement}: {}", found.render());
        assert!(found.design.is_complete(), "{statement}");
        let (_, body) = procedural(&found, "top", 0);
        found.design.stmt_text(body)
    };
    for (written, stands_for) in forms {
        assert_eq!(lowered(written), lowered(stands_for), "{written}");
    }

    let found = systemverilog(concat!(
        "module top;\n",
        "  int x, y, i;\n",
        "  initial begin\n",
        "    x += y;\n",
        "    x++;\n",
        "    for (i = 0; i < 4; i++) x--;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    assert!(found.design.is_complete());
    let position = |id: ExprId| {
        found
            .design
            .position(expr(&found, id).loc)
            .map(|position| position.to_string())
    };
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let [sum, bump, r#loop, ..] = &stmts[..] else {
        panic!("three statements, found {stmts:?}")
    };

    let StmtKind::Assign {
        blocking,
        lhs,
        rhs,
        control,
    } = &stmt(&found, *sum).kind
    else {
        panic!("`x += y` is an assignment");
    };
    assert!(*blocking && control.is_none());
    let Binary {
        op: BinaryOp::Add,
        lhs: current,
        rhs: operand,
    } = &expr(&found, *rhs).kind
    else {
        panic!("`x += y` adds");
    };
    assert_ne!(*lhs, *current, "the target and the operand are two nodes");
    assert_eq!(refers(&found, *lhs), "x");
    assert_eq!(refers(&found, *current), "x");
    assert_eq!(refers(&found, *operand), "y");
    assert_eq!(position(*rhs).as_deref(), Some("top.sv:4:7"));

    let StmtKind::Assign {
        blocking: true,
        lhs,
        rhs,
        control: None,
    } = &stmt(&found, *bump).kind
    else {
        panic!("`x++` is a blocking assignment");
    };
    assert_eq!(refers(&found, *lhs), "x");
    let Binary {
        op: BinaryOp::Add,
        lhs: current,
        rhs: one,
    } = &expr(&found, *rhs).kind
    else {
        panic!("`x++` adds");
    };
    assert_ne!(*lhs, *current);
    assert_eq!(refers(&found, *current), "x");
    assert_eq!(integer(&found, *one), (32, "0".repeat(31) + "1", true));
    assert_eq!(position(*one).as_deref(), Some("top.sv:5:6"));

    let StmtKind::For {
        init: Some(init),
        step: Some(step),
        body,
        ..
    } = &stmt(&found, *r#loop).kind
    else {
        panic!("a `for` statement");
    };
    assert_eq!(found.design.stmt_text(*init), "i = 0;");
    assert_eq!(found.design.stmt_text(*step), "i = i + 1;");
    assert_eq!(found.design.stmt_text(*body), "x = x - 1;");

    // The initialization of a `for` header assigns with `=` alone: `++i`
    // there is an error at its operator, which is not lowered (IEEE 1800
    // Annex A.6.8). The step still takes `--i`.
    let found = systemverilog(concat!(
        "module top;\n",
        "  int x, i;\n",
        "  initial for (++i; i > 0; --i) x++;\n",
        "endmodule\n",
    ));
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert_eq!(diagnostic.code, Code::Syntax);
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(
        found
            .design
            .position(diagnostic.loc.unwrap())
            .unwrap()
            .to_string(),
        "top.sv:3:16"
    );
    assert_eq!(
        found.design.sources().text(diagnostic.loc.unwrap()),
        Some("++")
    );
    let StmtKind::For {
        init: None,
        step: Some(step),
        body,
        ..
    } = &stmt(&found, procedural(&found, "top", 0).1).kind
    else {
        panic!("a `for` statement: {}", found.render());
    };
    assert_eq!(found.design.stmt_text(*step), "i = i - 1;");
    assert_eq!(found.design.stmt_text(*body), "x = x + 1;");

    // Neither is of Verilog-2005, where the operator is an error.
    let verilog = plain("module top;\n  integer x;\n  initial x += 1;\nendmodule\n");
    let [diagnostic] = verilog.diagnostics.as_slice() else {
        panic!("{}", verilog.render());
    };
    assert_eq!(diagnostic.code, Code::Syntax);
    assert_eq!(diagnostic.message, "`+=` requires SystemVerilog");
    assert_eq!(
        verilog.design.sources().text(diagnostic.loc.unwrap()),
        Some("+=")
    );
    assert!(verilog.has_errors());
}

/// A `do` loop (IEEE 1800 §12.7.5) holds its statement and the condition
/// tested after each pass. The statement is lowered once, with the names of
/// the scope the loop stands in: a block of it opens a scope, a `disable`
/// in it finds the block, and a name the statement declares is no name in
/// the condition.
#[test]
fn a_do_loop_holds_its_statement_and_the_condition_tested_after_each_pass() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int x, c;\n",
        "  logic clk;\n",
        "  initial begin\n",
        "    x = 0; c = 0;\n",
        "    do begin x = x + 1; c = c + 1; end while (x < 3);\n",
        "    do x++; while (x < 0);\n",
        "    do ; while (x > 0);\n",
        "    do begin : again\n",
        "      x = x + 1;\n",
        "      if (x > 10) disable again;\n",
        "    end while (c < 20);\n",
        "    loop: do x = x - 1; while (x > 0);\n",
        "    do @(posedge clk); while (x < 0);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    assert!(found.design.is_complete());
    let (_, body) = procedural(&found, "top", 0);
    assert_eq!(
        found.design.stmt_text(body),
        "begin x = 0; c = 0; \
         do begin x = x + 1; c = c + 1; end while (x < 3); \
         do x = x + 1; while (x < 0); \
         do ; while (x > 0); \
         do begin : again x = x + 1; if (x > 10) disable again; end while (c < 20); \
         begin : loop do x = x - 1; while (x > 0); end \
         do @(posedge clk); while (x < 0); \
         end"
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let [_, _, counted, once, empty, again, labelled, timed, ..] = &stmts[..] else {
        panic!("eight statements, found {stmts:?}");
    };
    let stmt_position = |id: StmtId| {
        found
            .design
            .position(stmt(&found, id).loc)
            .map(|position| position.to_string())
    };
    for r#loop in [counted, once, empty, again, timed] {
        let StmtKind::DoWhile {
            cond,
            body: statement,
        } = &stmt(&found, *r#loop).kind
        else {
            panic!("{} is a `do` loop", found.design.stmt_text(*r#loop));
        };
        assert_eq!(stmt(&found, *r#loop).children(), [*statement]);
        assert_eq!(stmt(&found, *r#loop).exprs(), [*cond]);
    }

    let StmtKind::DoWhile {
        cond,
        body: statement,
    } = &stmt(&found, *counted).kind
    else {
        unreachable!("checked above");
    };
    assert_eq!(stmt_position(*counted).as_deref(), Some("top.sv:6:5"));
    assert_eq!(
        found.design.stmt_text(*statement),
        "begin x = x + 1; c = c + 1; end"
    );
    assert_eq!(found.design.expr_text(*cond), "x < 3");
    assert_eq!(
        found
            .design
            .position(expr(&found, *cond).loc)
            .map(|position| position.to_string()),
        Some("top.sv:6:47".to_owned())
    );
    // The statement is written before the condition and lowered first.
    assert!(stmt(&found, *statement).loc.start < expr(&found, *cond).loc.start);
    let Binary {
        op: BinaryOp::Less,
        lhs,
        rhs,
    } = &expr(&found, *cond).kind
    else {
        panic!("`x < 3` is a comparison");
    };
    assert_eq!(refers(&found, *lhs), "x");
    assert_eq!(integer(&found, *rhs), (32, "0".repeat(30) + "11", true));

    let StmtKind::DoWhile { body: bump, .. } = &stmt(&found, *once).kind else {
        unreachable!("checked above");
    };
    assert_eq!(found.design.stmt_text(*bump), "x = x + 1;");
    let StmtKind::DoWhile { body: null, .. } = &stmt(&found, *empty).kind else {
        unreachable!("checked above");
    };
    assert!(matches!(stmt(&found, *null).kind, StmtKind::Null));

    // A named block of the statement is a block `disable` targets.
    let StmtKind::DoWhile { body: block, .. } = &stmt(&found, *again).kind else {
        unreachable!("checked above");
    };
    let StmtKind::Block {
        name: Some(name),
        stmts,
    } = &stmt(&found, *block).kind
    else {
        panic!("`again` names the block of the statement");
    };
    assert_eq!(name, "again");
    let [bump, check] = &stmts[..] else {
        panic!("two statements in `again`, found {stmts:?}");
    };
    assert_eq!(found.design.stmt_text(*bump), "x = x + 1;");
    let StmtKind::If { then: disable, .. } = &stmt(&found, *check).kind else {
        panic!("an `if` statement");
    };
    let StmtKind::Disable {
        name,
        target: Some(target),
    } = &stmt(&found, *disable).kind
    else {
        panic!("a `disable` with a target");
    };
    assert_eq!(name, "again");
    assert_eq!(*target, *block);

    // A label before `do` names an enclosing block, as before any statement.
    let StmtKind::Block {
        name: Some(name),
        stmts,
    } = &stmt(&found, *labelled).kind
    else {
        panic!("`loop` names the block around the `do` loop");
    };
    assert_eq!(name, "loop");
    let [inner] = &stmts[..] else {
        panic!("one statement in `loop`, found {stmts:?}");
    };
    assert!(matches!(
        stmt(&found, *inner).kind,
        StmtKind::DoWhile { .. }
    ));

    let StmtKind::DoWhile { body: wait, .. } = &stmt(&found, *timed).kind else {
        unreachable!("checked above");
    };
    assert!(matches!(stmt(&found, *wait).kind, StmtKind::Event { .. }));

    // The condition stands outside the statement, so a name the statement
    // declares is no name there, as neither reference reads one.
    let found = systemverilog(concat!(
        "module top;\n",
        "  int x;\n",
        "  initial do begin int k = 1; x = k; end while (k);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:3:49: nothing declares `k`".to_owned()],
        "{}",
        found.render()
    );
    assert!(
        found
            .diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.contains("elaborated yet")),
        "{}",
        found.render()
    );
}

/// A `unique`, `unique0` or `priority` before an `if` or a `case` (IEEE
/// 1800 §12.4.2, §12.5.3) is held on the statement as its qualifier, and the
/// statement is lowered as it is without one: its condition, its branches
/// and its arms are the same, and its position is the keyword's. The
/// text of the statement keeps the qualifier as it is written.
#[test]
fn a_qualified_if_or_case_holds_its_qualifier() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int x;\n",
        "  int n;\n",
        "  initial begin : run\n",
        "    unique if (x == 1) n = 1; else if (x == 2) n = 2;\n",
        "    unique0 if (x == 1) n = n + 1;\n",
        "    priority if (x == 1) n = n + 1; else n = 3;\n",
        "    unique case (x) 1: n = 4; default: n = 5; endcase\n",
        "    unique0 casez (x) 2'b1?: n = 6; endcase\n",
        "    priority casex (x) 2'b1x: n = 7; default: n = 8; endcase\n",
        "    if (x) n = 9;\n",
        "    case (x) 1: n = 10; endcase\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    assert!(found.design.is_complete());
    let (_, body) = procedural(&found, "top", 0);
    assert_eq!(
        found.design.stmt_text(body),
        "begin : run \
         unique if (x == 1) n = 1; else if (x == 2) n = 2; \
         unique0 if (x == 1) n = n + 1; \
         priority if (x == 1) n = n + 1; else n = 3; \
         unique case (x) 1: n = 4; default: n = 5; endcase \
         unique0 casez (x) 2'b1z: n = 6; endcase \
         priority casex (x) 2'b1x: n = 7; default: n = 8; endcase \
         if (x) n = 9; \
         case (x) 1: n = 10; endcase \
         end"
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let [unique, unique0, priority, unique_case, unique0_case, priority_case, plain_if, plain_case, ..] =
        &stmts[..]
    else {
        panic!("eight statements, found {stmts:?}");
    };
    let keyword = |id: StmtId, position: &str, text: &str| {
        assert_eq!(
            found
                .design
                .position(stmt(&found, id).loc)
                .map(|position| position.to_string()),
            Some(position.to_owned()),
            "{}",
            found.design.stmt_text(id)
        );
        let text_at = found
            .design
            .sources()
            .text(stmt(&found, id).loc)
            .expect("the statement in its source");
        assert!(
            text_at.starts_with(text),
            "`{text}` stands where `{position}` is, found `{text_at}`"
        );
    };
    let qualifier = |id: StmtId| match &stmt(&found, id).kind {
        StmtKind::If { qualifier, .. } | StmtKind::Case { qualifier, .. } => *qualifier,
        other => panic!("an `if` or a `case` statement, found {other:?}"),
    };
    for (id, written, expected, position) in [
        (*unique, "unique", Some(Qualifier::Unique), "top.sv:5:5"),
        (*unique0, "unique0", Some(Qualifier::Unique0), "top.sv:6:5"),
        (
            *priority,
            "priority",
            Some(Qualifier::Priority),
            "top.sv:7:5",
        ),
        (
            *unique_case,
            "unique",
            Some(Qualifier::Unique),
            "top.sv:8:5",
        ),
        (
            *unique0_case,
            "unique0",
            Some(Qualifier::Unique0),
            "top.sv:9:5",
        ),
        (
            *priority_case,
            "priority",
            Some(Qualifier::Priority),
            "top.sv:10:5",
        ),
        (*plain_if, "if", None, "top.sv:11:5"),
        (*plain_case, "case", None, "top.sv:12:5"),
    ] {
        assert_eq!(qualifier(id), expected, "`{written}`");
        keyword(id, position, written);
    }
    for (id, keyword) in [
        (Qualifier::Unique, "unique"),
        (Qualifier::Unique0, "unique0"),
        (Qualifier::Priority, "priority"),
    ] {
        assert_eq!(id.keyword(), keyword);
    }

    // The branches, the arms and the expressions are those of the
    // statement without its qualifier.
    let StmtKind::If {
        then,
        otherwise: Some(otherwise),
        ..
    } = &stmt(&found, *unique).kind
    else {
        unreachable!("checked above");
    };
    assert_eq!(found.design.stmt_text(*then), "n = 1;");
    assert_eq!(found.design.stmt_text(*otherwise), "if (x == 2) n = 2;");
    assert_eq!(stmt(&found, *unique).children(), [*then, *otherwise]);
    assert_eq!(stmt(&found, *unique).exprs().len(), 1);
    let StmtKind::Case {
        kind,
        arms,
        default: Some(default),
        ..
    } = &stmt(&found, *priority_case).kind
    else {
        unreachable!("checked above");
    };
    assert_eq!(*kind, CaseKind::CaseX);
    let [arm] = &arms[..] else {
        panic!("one arm, found {arms:?}");
    };
    assert_eq!(found.design.stmt_text(arm.body.unwrap()), "n = 7;");
    assert_eq!(found.design.stmt_text(*default), "n = 8;");
    assert_eq!(
        stmt(&found, *priority_case).children(),
        [arm.body.unwrap(), *default]
    );

    // The qualifier is of IEEE 1800: read as Verilog-2005, `unique` and
    // `priority` are identifiers, and the statement is a syntax error.
    let verilog = "module top;\n  integer x, n;\n  initial begin\n    unique if (x == 1) n = 1; else n = 2;\n    priority case (x) 1: n = 3; endcase\n  end\nendmodule\n";
    assert!(
        !Language::Verilog2005.parse(verilog).is_ok(),
        "read as Verilog-2005, `unique` and `priority` are identifiers"
    );
}

/// The `edge` keyword and the `iff` qualifier of an event control (IEEE
/// 1800 §9.4.2, §9.4.2.3) are read into the design, where each was
/// reported as not elaborated yet. An item waits for the edge written
/// before it, `edge` being a posedge or a negedge, and only while the
/// condition written after it is true. The condition belongs to the item
/// it follows, as `iff` has precedence over `or`; it is an expression of
/// the statement, lowered in the scope the control stands in, and the
/// text of the control prints as it is written.
#[test]
fn an_event_control_item_holds_its_edge_and_its_iff_condition() {
    let found = systemverilog(concat!(
        "module top #(parameter W = 2);\n",
        "  logic clk, rst, en, a, b, c, d, q;\n",
        "  always_ff @(posedge clk iff en == W) q <= d;\n",
        "  always @(a or b iff c) q = d;\n",
        "  always @(edge clk iff en, negedge rst or d) q = d;\n",
        "  always @(edge clk) q = d;\n",
        "  initial begin : run\n",
        "    logic on;\n",
        "    q <= repeat (2) @(edge clk iff on) d;\n",
        "    @(posedge clk) q = 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let items = |control: &iapyx::design::EventControl| {
        control
            .items
            .iter()
            .map(|item| {
                (
                    item.edge,
                    found.design.expr_text(item.expr),
                    item.cond.map(|cond| found.design.expr_text(cond)),
                )
            })
            .collect::<Vec<_>>()
    };
    let control = |index: usize| match &stmt(&found, procedural(&found, "top", index).1).kind {
        StmtKind::Event { control, .. } => control.clone(),
        kind => panic!("process {index} opens with an event control, found {kind:?}"),
    };
    let (construct, body) = procedural(&found, "top", 0);
    assert_eq!(construct, Construct::AlwaysFF);
    assert_eq!(
        items(&control(0)),
        [(
            Some(Edge::Posedge),
            "clk".to_owned(),
            Some("en == W".to_owned())
        )]
    );
    assert_eq!(
        found.design.stmt_text(body),
        "@(posedge clk iff en == W) q <= d;"
    );
    // `iff` qualifies the item it follows, not the whole list.
    assert_eq!(
        items(&control(1)),
        [
            (None, "a".to_owned(), None),
            (None, "b".to_owned(), Some("c".to_owned())),
        ]
    );
    assert_eq!(
        found.design.stmt_text(procedural(&found, "top", 1).1),
        "@(a or b iff c) q = d;"
    );
    assert_eq!(
        items(&control(2)),
        [
            (Some(Edge::Both), "clk".to_owned(), Some("en".to_owned())),
            (Some(Edge::Negedge), "rst".to_owned(), None),
            (None, "d".to_owned(), None),
        ]
    );
    assert_eq!(
        found.design.stmt_text(procedural(&found, "top", 2).1),
        "@(edge clk iff en or negedge rst or d) q = d;"
    );
    assert_eq!(
        items(&control(3)),
        [(Some(Edge::Both), "clk".to_owned(), None)]
    );
    assert_eq!(
        found.design.stmt_text(procedural(&found, "top", 3).1),
        "@(edge clk) q = d;"
    );
    for edge in [
        (Edge::Posedge, "posedge"),
        (Edge::Negedge, "negedge"),
        (Edge::Both, "edge"),
    ] {
        assert_eq!(edge.0.keyword(), edge.1);
    }

    // An intra-assignment control reads the same way, and its condition
    // is an expression of the assignment, naming the variable of the block.
    let (_, body) = procedural(&found, "top", 4);
    assert_eq!(
        found.design.stmt_text(body),
        "begin : run q <= repeat (2) @(edge clk iff on) d; @(posedge clk) q = 1; end"
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let [assign, wait, ..] = &stmts[..] else {
        panic!("two statements, found {stmts:?}");
    };
    let StmtKind::Assign {
        control: Some(iapyx::design::TimingControl::Event(event)),
        ..
    } = &stmt(&found, *assign).kind
    else {
        panic!("an assignment with an intra-assignment event control")
    };
    assert_eq!(
        items(event),
        [(Some(Edge::Both), "clk".to_owned(), Some("on".to_owned()))]
    );
    let cond = event.items[0].cond.expect("the condition");
    let Ref(on) = expr(&found, cond).kind else {
        panic!("the condition names the variable of the block")
    };
    assert_eq!(found.design.object_path(on), "top.run.on");
    assert!(stmt(&found, *assign).exprs().contains(&cond));
    let StmtKind::Event {
        control: waited, ..
    } = &stmt(&found, *wait).kind
    else {
        panic!("an event control")
    };
    assert_eq!(
        items(waited),
        [(Some(Edge::Posedge), "clk".to_owned(), None)]
    );
}

#[test]
fn an_edge_requires_an_integral_result_at_the_event_operand() {
    for (edge, operand, qualifier) in [
        ("edge", "r", ""),
        ("edge", "(r + 1.0)", ""),
        ("posedge", "r", " iff en"),
        ("negedge", "r", " iff en"),
        ("edge", "ev", ""),
    ] {
        let source = format!(
            "module top; real r; event ev; logic en, q;\n\
             always @({edge} {operand}{qualifier}) q = 1; endmodule"
        );
        let found = systemverilog(&source);
        let [error] = &found.diagnostics[..] else {
            panic!("expected one error for {source}: {}", found.render());
        };
        assert_eq!(error.severity, Severity::Error);
        assert_eq!(error.code, Code::EventControl);
        assert!(error.message.contains("integral"), "{}", found.render());
        assert_eq!(
            found.design.sources().text(error.loc.unwrap()),
            Some(operand)
        );
    }

    let valid = systemverilog(concat!(
        "module top; real r; event ev; logic q;\n",
        "  always @(r or ev or edge (r > 0.0)) q = 1;\n",
        "  initial begin : local_clock\n",
        "    logic [3:0] r;\n",
        "    q <= repeat (2) @(posedge r) 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(valid.diagnostics.is_empty(), "{}", valid.render());
}

#[test]
fn an_ill_typed_edge_operand_reports_its_underlying_error_once() {
    for (operand, code, message) in [
        ("r & 1'b1", Code::EventControl, "integral operands"),
        ("missing", Code::Undeclared, "nothing declares"),
    ] {
        let found = systemverilog(&format!(
            "module top; real r; logic q; always @(edge ({operand})) q = 1; endmodule"
        ));
        let [error] = &found.diagnostics[..] else {
            panic!("expected one error for {operand}: {}", found.render());
        };
        assert_eq!(error.code, code);
        assert!(error.message.contains(message), "{}", found.render());
    }
}

/// `edge` in an event control and the `iff` qualifier are of IEEE 1800
/// (§9.4.2): read as Verilog-2005, each is a syntax error of the parser,
/// as both references refuse them read as 1364-2005, and `iff` is an
/// identifier there. An `iff` after an unparenthesized `@`, which names
/// one event (A.6.5), and the `edge [01]` of a timing check, which no
/// event control takes, are syntax errors of IEEE 1800 as well.
#[test]
fn edge_and_iff_require_systemverilog_and_their_misplaced_forms_are_syntax_errors() {
    for (language, file, text, problem) in [
        (
            Language::Verilog2005,
            "top.v",
            concat!(
                "module top;\n",
                "  reg clk, x;\n",
                "  always @(edge clk) x = 1;\n",
                "endmodule\n",
            ),
            "top.v:3:12: error: expected an expression, found `edge`",
        ),
        (
            Language::Verilog2005,
            "top.v",
            concat!(
                "module top;\n",
                "  reg a, b, x;\n",
                "  always @(a iff b) x = 1;\n",
                "endmodule\n",
            ),
            "top.v:3:14: error: expected `)`, found `iff`",
        ),
        (
            Language::SystemVerilog,
            "top.sv",
            concat!(
                "module top;\n",
                "  logic clk, en, x;\n",
                "  always @clk iff en x = 1;\n",
                "endmodule\n",
            ),
            "top.sv:3:15: error: expected a statement, found `iff`",
        ),
        (
            Language::SystemVerilog,
            "top.sv",
            concat!(
                "module top;\n",
                "  logic clk, x;\n",
                "  always @(edge [01] clk) x = 1;\n",
                "endmodule\n",
            ),
            "top.sv:3:17: error: expected an expression, found `[`",
        ),
    ] {
        let parsed = language.parse(text);
        assert!(!parsed.is_ok(), "{text}");
        let rendered = parsed.render(file);
        assert!(
            rendered
                .lines()
                .next()
                .is_some_and(|line| line.contains(problem)),
            "{text}: the first error is not `{problem}`:\n{rendered}"
        );
    }

    // `iff` is an identifier of Verilog-2005: an event named `iff` is read.
    let found = plain(concat!(
        "module top;\n",
        "  reg x;\n",
        "  event iff;\n",
        "  always @(iff) x = 1;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let StmtKind::Event { control, .. } = &stmt(&found, procedural(&found, "top", 0).1).kind else {
        panic!("an event control")
    };
    assert_eq!(control.items.len(), 1);
    assert_eq!(refers(&found, control.items[0].expr), "iff");
    assert_eq!(control.items[0].cond, None);
}

#[test]
fn an_if_qualifier_in_an_else_if_chain_is_rejected_at_the_keyword() {
    for outer in ["", "unique "] {
        for inner in ["unique", "unique0", "priority"] {
            let text = format!(
                "module top;\n  bit a, b;\n  int n;\n  initial {outer}if (a) n = 1; else\n    {inner} if (b) n = 2; else n = 3;\nendmodule\n"
            );
            let found = systemverilog(&text);
            assert!(found.has_errors(), "{text}");
            let [diagnostic] = &found.diagnostics[..] else {
                panic!("{text}\n{}", found.render());
            };
            assert_eq!(diagnostic.code, Code::Syntax);
            let loc = diagnostic.loc.expect("a location on the misplaced keyword");
            assert_eq!(found.design.sources().text(loc), Some(inner));
            assert_eq!(
                found.design.position(loc).unwrap().to_string(),
                "top.sv:5:5"
            );
            assert_eq!(
                diagnostic.message,
                format!("a `{inner}` qualifier is only allowed on the first `if` in an `if`–`else if` chain")
            );
        }
    }
}

#[test]
fn a_qualifier_before_any_other_statement_is_rejected_at_the_next_token() {
    for (qualifier, statement, unexpected) in [
        ("priority", "while (a) n = 1;", "while"),
        ("unique0", "repeat (a) n = 1;", "repeat"),
        ("unique", "n = 1;", "n"),
    ] {
        let text = format!(
            "module top;\n  bit a;\n  int n;\n  initial {qualifier}\n    {statement}\nendmodule\n"
        );
        let found = systemverilog(&text);
        assert!(found.has_errors(), "{text}");
        let [diagnostic] = &found.diagnostics[..] else {
            panic!("{text}\n{}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Syntax);
        let loc = diagnostic.loc.expect("a location on the unexpected token");
        assert_eq!(found.design.sources().text(loc), Some(unexpected));
        assert_eq!(
            found.design.position(loc).unwrap().to_string(),
            "top.sv:5:5"
        );
        assert_eq!(
            diagnostic.message,
            format!(
                "expected `if`, `case`, `casez` or `casex` after a qualifier, found `{unexpected}`"
            )
        );
        let (_, body) = procedural(&found, "top", 0);
        assert_eq!(found.design.stmt_text(body), statement);
    }
}

#[test]
fn an_else_branch_can_hold_a_block_with_a_qualified_if_or_a_qualified_case() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  bit a, b;\n",
        "  int n;\n",
        "  initial unique if (a) n = 1; else if (b) n = 2;\n",
        "    else begin priority if (b) n = 3; else n = 4; end\n",
        "  initial if (a) n = 1; else unique case (b) 1: n = 2; endcase\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
}

#[test]
fn a_labeled_if_in_an_else_branch_starts_a_chain_of_its_own() {
    // A label makes the `if` the body of an implicit named block
    // (IEEE 1800 §9.3.5), so its qualifier is the first of a new chain
    // (§12.4.2). The same `if` without the label is still rejected.
    for qualifier in ["unique", "unique0", "priority"] {
        let labeled = format!(
            "module top;\n  bit a, b;\n  int n;\n  initial unique if (a) n = 1; else sub: {qualifier} if (b) n = 2;\nendmodule\n"
        );
        let found = systemverilog(&labeled);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());

        let direct = labeled.replace("sub: ", "");
        let found = systemverilog(&direct);
        let [diagnostic] = &found.diagnostics[..] else {
            panic!("{direct}\n{}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Syntax);
        let loc = diagnostic.loc.expect("a location on the misplaced keyword");
        assert_eq!(found.design.sources().text(loc), Some(qualifier));
    }
}

#[test]
fn a_qualified_statement_is_at_its_keyword_after_a_label_or_attributes() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  bit a;\n",
        "  int n;\n",
        "  initial sub: unique if (a) n = 0;\n",
        "  initial (* keep = 1 *) priority case (a) 1: n = 1; endcase\n",
        "  initial (* keep = 1 *) unique0 if (a) n = 2;\n",
        "  initial lab: priority case (a) 1: n = 3; endcase\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let starts = |id: StmtId, position: &str, text: &str| {
        let loc = stmt(&found, id).loc;
        assert_eq!(
            found.design.position(loc).unwrap().to_string(),
            position,
            "{}",
            found.design.stmt_text(id)
        );
        let at = found.design.sources().text(loc).expect("source text");
        assert!(at.starts_with(text), "expected `{text}`, found `{at}`");
    };
    // A labeled block keeps the position of its label; the statement it
    // holds is at the qualifier.
    for (index, label, position, inner) in [
        (0, "sub", "top.sv:4:11", "top.sv:4:16"),
        (3, "lab", "top.sv:7:11", "top.sv:7:16"),
    ] {
        let (_, body) = procedural(&found, "top", index);
        starts(body, position, label);
        let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
            panic!("a labeled block");
        };
        let [qualified] = &stmts[..] else {
            panic!("one statement, found {stmts:?}");
        };
        starts(
            *qualified,
            inner,
            if index == 0 { "unique" } else { "priority" },
        );
    }
    let (_, body) = procedural(&found, "top", 1);
    starts(body, "top.sv:5:26", "priority");
    let (_, body) = procedural(&found, "top", 2);
    starts(body, "top.sv:6:26", "unique0");
}

#[test]
fn every_construct_elaboration_does_not_read_is_reported_under_its_section() {
    let found = systemverilog(concat!(
        "package pk; endpackage\n",
        "program pg; endprogram\n",
        "interface itf; endinterface\n",
        "class c; endclass\n",
        "checker chk; endchecker\n",
        "primitive udp1(out, a); output out; input a; table 0 : 0; endtable endprimitive\n",
        "config cfg; design top; endconfig\n",
        "module top;\n",
        "  wire x, y;\n",
        "  genvar gi;\n",
        "  generate if (1) begin : g wire w; end endgenerate\n",
        "  import pk::*;\n",
        "  bind top other u();\n",
        "  initial assert (x) else $error(\"e\");\n",
        "  property pr; x |-> y; endproperty\n",
        "  clocking cb @(posedge x); endclocking\n",
        "  covergroup cg; endgroup\n",
        "  import \"DPI-C\" function void f();\n",
        "  constraint other::c { x > 0; }\n",
        "  wire [3:0] r [0:$shortrealtobits(4)];\n",
        "  specify specparam t = 1; (x => y) = t; endspecify\n",
        "  parameter struct packed { logic a; } S = 1;\n",
        "  function fnc; input a; fnc = a; endfunction\n",
        "  task tsk; input a; $display(a); endtask\n",
        "  initial begin\n",
        "    x = int'(y); x = x inside {1}; if (x matches 1) ; x = {>>{y}}; x = new [4];\n",
        "    case (x) inside 1: ; endcase\n",
        "    while (x) begin break; continue; end do x++; while (x); foreach (r[i]) ; return;\n",
        "    wait_order(x, y); randcase 1: ; endcase\n",
        "    x = u1.x; fnc(x); tsk(x);\n",
        "    begin : blk localparam lp = 1; end\n",
        "  end\n",
        "  initial #1ns x = 1;\n",
        "endmodule\n",
        "module other; parameter p = 1; endmodule\n",
        "module automatic auto; initial begin : blk int v; end endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert!(
        errors
            .iter()
            .all(|error| error.contains("is not elaborated yet")
                || error.contains("nothing declares")),
        "{errors:#?}"
    );
    let mut sections: Vec<&str> = found.unsupported().map(Section::id).collect();
    sections.sort();
    sections.dedup();
    assert_eq!(
        sections,
        [
            "assertions",
            "bind",
            "checkers",
            "classes",
            "clocking",
            "config",
            "constraints",
            "coverage",
            "dpi",
            "interfaces",
            "local_declarations",
            "names",
            "packages",
            "parameters",
            "programs",
            "specify",
            "sv_expressions",
            "sv_statements",
            "tasks_functions",
            "typing",
            "udps",
        ]
    );
    assert!(!found.design.is_complete());
    assert!(found.has_errors());
    // Every diagnostic names a place in the file.
    assert!(found.diagnostics.iter().all(|diagnostic| diagnostic
        .loc
        .and_then(|loc| found.design.position(loc))
        .is_some_and(|position| position.file == "top.sv")));
}

#[test]
fn a_text_macro_left_unexpanded_and_an_attribute_are_read() {
    let found = plain(concat!(
        "`define WIRE wire w;\n",
        "module top;\n",
        "  (* keep *) `WIRE\n",
        "  (* full_case *) assign w = 1;\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.v:3:14: a text macro left unexpanded (IEEE 1364-2005 §19.3.1) is not elaborated yet".to_owned()]
    );
    let preprocessed = preprocessed(
        &[(
            "top.v",
            "`define WIRE wire w;\nmodule top;\n  (* keep *) `WIRE\n  assign w = 1;\nendmodule\n",
        )],
        &["top.v"],
    );
    assert!(!preprocessed.has_errors(), "{}", preprocessed.render());
    assert!(preprocessed.design.is_complete());
    assert_eq!(names(&preprocessed, "top"), ["w"]);
}

/// A specparam of a module body is read with its value: it takes the type
/// of its expression, or of the range its declaration writes, and it may
/// read the parameters of its scope and its other specparams (IEEE
/// 1364-2005 §3.12; IEEE 1800 §6.20.5). A delay and a process expression
/// read it by name, as they read a parameter.
#[test]
fn a_specparam_declaration_is_read_with_its_value() {
    let found = systemverilog(concat!(
        "module top(input a, output wire y);\n",
        "  parameter W = 8;\n",
        "  specparam delay = 50, rise = delay / 5;\n",
        "  specparam [7:0] wide = 300;\n",
        "  specparam scaled = W * 2;\n",
        "  specparam real_time = 1.5;\n",
        "  parameter p = 3;\n",
        "  wire w;\n",
        "  reg r;\n",
        "  assign #delay w = a;\n",
        "  and #(rise) g (y, a, a);\n",
        "  initial #rise r = wide;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let design = &found.design;
    let specparam = |path: &str| match &design.object(object(&found, path)).kind {
        ObjKind::Specparam { value, .. } => (value.clone(), design.object(object(&found, path)).ty),
        kind => panic!("`{path}` is {kind:?}, not a specparam"),
    };
    assert_eq!(specparam("top.delay").0, Some(Const::int(50, 32, true)));
    assert_eq!(design.r#type(specparam("top.delay").1).width(), Some(32));
    assert_eq!(specparam("top.rise").0, Some(Const::int(10, 32, true)));
    let (wide, ty) = specparam("top.wide");
    assert_eq!(wide, Some(Const::int(44, 8, false)));
    assert_eq!(design.r#type(ty).to_string(), "logic [7:0]");
    assert_eq!(specparam("top.scaled").0, Some(Const::int(16, 32, true)));
    let (real, ty) = specparam("top.real_time");
    assert_eq!(real, Some(Const::Real(1.5)));
    assert_eq!(design.r#type(ty).element, Element::Real);
    assert!(matches!(
        &design.object(object(&found, "top.p")).kind,
        ObjKind::Param { value: Some(value), .. } if value == &Const::int(3, 32, true)
    ));
    // The delays of the continuous assignment, of the gate and of the
    // process name the specparams, and so does the expression of the process.
    let delays: Vec<iapyx::design::Delay> = design
        .processes_of(instance(&found, "top"))
        .filter_map(|process| match &design.process(process).kind {
            ProcessKind::Continuous {
                delay: Some(delay), ..
            }
            | ProcessKind::Gate {
                delay: Some(delay), ..
            } => Some(delay.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(delays.len(), 2, "the continuous assignment and the gate");
    for (delay, name) in delays.iter().zip(["delay", "rise"]) {
        let [value] = delay.values.as_ref() else {
            panic!("one value: {delay:?}");
        };
        assert_eq!(refers(&found, *value), name);
    }
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Delay { delay, .. } = &stmt(&found, body).kind else {
        panic!("the process opens with a delay control");
    };
    assert_eq!(refers(&found, delay.values[0]), "rise");
    let mut read = Vec::new();
    references(&found, body, &mut read);
    assert!(
        read.iter().any(|&read| design.object(read).name == "wide"),
        "the assignment reads `wide`"
    );
    // Verilog-2005 declares specparams the same way (IEEE 1364-2005 §3.12).
    let found = plain("module top; wire w; specparam d = 5; assign #d w = 1; endmodule\n");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
}

/// A specparam gives a delay or a timing check its value. A parameter, a
/// localparam, a range bound and a generate condition take their value from
/// a constant expression, and reading a specparam there is an error at the
/// read (IEEE 1800 §6.20.2, §6.20.5), as Verilator 5.054 reports it;
/// Icarus Verilog 13.0 accepts each with a warning.
#[test]
fn a_specparam_read_in_a_constant_expression_is_rejected() {
    let read = "`delay` is a specparam: its value is unavailable in this constant expression";
    for (program, position) in [
        (
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  parameter p = delay + 2;\n",
                "endmodule\n",
            ),
            "top.sv:3:17",
        ),
        (
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  localparam l = delay;\n",
                "endmodule\n",
            ),
            "top.sv:3:18",
        ),
        (
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  wire [delay - 1:0] w;\n",
                "endmodule\n",
            ),
            "top.sv:3:9",
        ),
        (
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  wire [$signed(delay):0] w;\n",
                "endmodule\n",
            ),
            "top.sv:3:17",
        ),
        (
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  reg r [0:delay];\n",
                "endmodule\n",
            ),
            "top.sv:3:12",
        ),
        (
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  if (delay) begin : g wire w; end\n",
                "endmodule\n",
            ),
            "top.sv:3:7",
        ),
        (
            concat!(
                "module leaf #(parameter n = 1); endmodule\n",
                "module top;\n",
                "  specparam delay = 50;\n",
                "  leaf #(delay) u();\n",
                "endmodule\n",
            ),
            "top.sv:4:10",
        ),
        (
            concat!(
                "module leaf #(parameter n = 1); endmodule\n",
                "module top;\n",
                "  specparam delay = 50;\n",
                "  leaf u();\n",
                "  defparam u.n = delay;\n",
                "endmodule\n",
            ),
            "top.sv:5:18",
        ),
        (
            // The range of a specparam is a constant expression too.
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  specparam [delay - 1:0] wide = 1;\n",
                "endmodule\n",
            ),
            "top.sv:3:14",
        ),
    ] {
        let found = systemverilog(program);
        assert!(found.has_errors(), "{program}\naccepted",);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("{position}: {read}")],
            "{program}"
        );
    }
}

#[test]
fn a_nonconstant_cast_width_is_reported_before_the_operand() {
    for declaration in ["integer W;", "wire [3:0] W;"] {
        for width in ["@W", "(@W)"] {
            let cast = format!("{width}'(NOPE)");
            for statement in [
                format!("localparam X = {cast};"),
                format!("wire [{cast}:0] x;"),
            ] {
                let error = "`W` is a variable: a constant expression may only read parameters, \
                             localparams, specparams, genvars and the members of enums";
                let column = statement.find('@').unwrap() + 1;
                let source = format!(
                    "module top;\n{declaration}\n{}\nendmodule",
                    statement.replace('@', "")
                );
                let found = systemverilog(&source);
                assert_eq!(
                    problems(&found, Severity::Error),
                    [format!("top.sv:3:{column}: {error}")],
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn a_specparam_cast_width_is_checked_at_the_name() {
    for width in ["@W", "(@W)"] {
        let cast = format!("{width}'(8'hAB)");
        for (statement, error) in [
            (
                format!("specparam W=4; localparam X={cast};"),
                "`W` is a specparam: its value is unavailable in this constant expression",
            ),
            (
                format!("specparam W=4; wire [{cast}:0] w;"),
                "`W` is a specparam: its value is unavailable in this constant expression",
            ),
            (
                format!("specparam X={cast}; specparam W=4;"),
                "`W` is used before its specparam declaration",
            ),
        ] {
            let column = statement.find('@').unwrap() + 1;
            let source = format!("module top;\n{}\nendmodule", statement.replace('@', ""));
            let found = systemverilog(&source);
            assert_eq!(
                problems(&found, Severity::Error),
                [format!("top.sv:2:{column}: {error}")],
                "{source}"
            );
        }
    }
}

#[test]
fn module_body_specparams_must_precede_their_uses() {
    // Mark the use so the assertion also checks the diagnostic's column.
    for statement in [
        "specparam A = @D+1; specparam D=2;",
        "specparam A = @D+1, D=2;",
        "specparam A = @\\D +1; specparam D=2;",
        "localparam A = @D; specparam D=2;",
        "initial $display(@D); specparam D=2;",
        "initial #@D $display(1); specparam D=2;",
        "wire w; assign #@D w=1; specparam D=2;",
        "wire #@D w; specparam D=2;",
        "wire w; not #(@D) gate1(w, 1'b0); specparam D=2;",
        "leaf #(@D) u(); specparam D=2;",
        "leaf u(.@D); specparam D=2;",
        "if (1) begin wire w; assign #@D w=1; end specparam D=2;",
        "localparam N = $bits(1'b0 + @D); specparam [7:0] D=2;",
        "wire [$bits(@D)-1:0] w; specparam [7:0] D=2;",
        "wire [@D-1:0] w; specparam D=2;",
        "function integer f(); return $bits(@D); endfunction specparam D=2; localparam N=f();",
        "function integer f(input integer x); return x; endfunction localparam K=f(0); specparam A=f(@D); specparam D=2;",
    ] {
        let column = statement.find('@').unwrap() + 1;
        let program = format!(
            "module top;\n{}\nendmodule\nmodule leaf #(parameter K=1)(input wire D); endmodule",
            statement.replace('@', "")
        );
        let found = systemverilog(&program);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:2:{column}: `D` is used before its specparam declaration")],
            "{program}\n{}", found.render()
        );
    }
}

#[test]
fn specparams_reserve_hierarchy_names_in_their_module_scope() {
    let found = systemverilog(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  if (1) begin leaf u(); end\n",
        "  specparam genblk1 = 7, genblk01 = 2;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    instance(&found, "top.genblk001.u");

    for (first, second, position) in [
        ("specparam x = 2;", "leaf x();", 8),
        ("leaf x();", "specparam x = 2;", 13),
        ("specparam x = 2;", "if (1) begin : x end", 18),
        ("if (1) begin : x end", "specparam x = 2;", 13),
        ("specparam x = 2;", "initial begin : x end", 19),
        ("initial begin : x end", "specparam x = 2;", 13),
        ("specparam x = 2;", "genvar x;", 10),
        ("genvar x;", "specparam x = 2;", 13),
        ("specparam x = 2;", "wire x;", 8),
        ("wire x;", "specparam x = 2;", 13),
    ] {
        let program =
            format!("module leaf; endmodule\nmodule top;\n  {first}\n  {second}\nendmodule\n");
        let found = systemverilog(&program);
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{program}\n{}", found.render());
        assert!(
            errors[0].starts_with(&format!("top.sv:4:{position}: `x` is declared twice")),
            "{program}\n{}",
            found.render()
        );
    }
    let found = systemverilog("module top(x); input x; specparam x = 2; endmodule");
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:1:35: `x` is declared twice in one scope"],
    );
}

#[test]
fn fixed_size_queries_use_specparam_types_without_reading_their_values() {
    let found = systemverilog(concat!(
        "module leaf #(parameter W = 8);\n",
        "  specparam [W-1:0] D = N;\n",
        "  specparam E = 4'd3;\n",
        "  function integer width_of_d(); return $bits(D); endfunction\n",
        "  localparam N = $bits(D), M = width_of_d(), E_WIDTH = $bits(E);\n",
        "  localparam COMPOUND = $bits((D[2:0] + 6'd1));\n",
        "  wire [$bits(D)-1:0] w;\n",
        "endmodule\n",
        "module top; leaf u(); leaf #(12) v(); endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    for (inst, width) in [("top.u", 8), ("top.v", 12)] {
        for (name, expected) in [("N", width), ("M", width), ("COMPOUND", 6), ("E_WIDTH", 4)] {
            let object = design.object(object(&found, &format!("{inst}.{name}")));
            assert!(
                matches!(
                    &object.kind,
                    ObjKind::Param { value: Some(value), .. } if value == &Const::int(expected, 32, true)
                ),
                "{inst}.{name}: {:?}",
                object.kind
            );
        }
        let wire = design.object(object(&found, &format!("{inst}.w")));
        assert_eq!(design.r#type(wire.ty).width(), Some(width));
    }
    for statement in [
        "localparam N = $clog2(D);",
        "localparam N = $bits({D{1'b1}});",
        "function integer f(input integer n); return n; endfunction localparam N = f(D);",
        "function integer f(); return D; endfunction localparam N = f();",
    ] {
        let program = format!("module top; specparam [7:0] D = 3; {statement} endmodule");
        let found = systemverilog(&program);
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| { error.contains("`D` is a specparam: its value is unavailable") }),
            "{program}\n{}",
            found.render()
        );
    }
}

#[test]
fn signal_width_queries_use_the_module_time_unit_in_bounds() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  timeunit 1us/1ns;\n",
        "  function int width(); return int'(8us); endfunction\n",
        "  wire [width()-1:0] n;\n",
        "  localparam W = $bits(n);\n",
        "  wire [W-1:0] copy;\n",
        "  wire [$bits(n)-1:0] direct;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "W"), Some(Const::int(8, 32, true)));
    for name in ["top.n", "top.copy", "top.direct"] {
        let net = found.design.object(object(&found, name));
        assert_eq!(found.design.r#type(net.ty).width(), Some(8), "{name}");
    }
}

#[test]
fn signal_width_queries_resolve_bound_functions_in_their_declaring_scope() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter P = 8;\n",
        "  function int width(input int extra); return P + extra; endfunction\n",
        "  if (1) begin : g\n",
        "    localparam P = 4, EXTRA = 0;\n",
        "    wire [width(EXTRA)-1:0] n;\n",
        "    wire [$bits(n)-1:0] copy;\n",
        "    if ($bits(n) == 8) begin : taken wire yes; end\n",
        "    else begin : skipped wire no; end\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["top.g.n", "top.g.copy"] {
        let net = found.design.object(object(&found, name));
        assert_eq!(found.design.r#type(net.ty).width(), Some(8), "{name}");
    }
    assert!(matches!(
        found.design.find("top.g.taken"),
        Some(Found::Scope(_))
    ));
    assert!(found.design.find("top.g.skipped").is_none());
}

/// A `$bits` operand that names nothing, or one of a type that is not a
/// fixed-size bit-stream type, is reported at the operand in the typing
/// layer's words, a string variable reads its value and a net or a variable
/// read by its value in a constant expression still is (IEEE 1800-2017
/// §11.2.1, §20.6.2, §6.24.3).
#[test]
fn a_size_query_that_names_no_fixed_size_type_is_reported_at_the_operand() {
    for (program, error) in [
        (
            "module top; localparam int B = $bits(nope); endmodule\n",
            "top.sv:1:38: `nope` is not a name this scope knows",
        ),
        (
            "module top; wire [$bits(nope)-1:0] w; endmodule\n",
            "top.sv:1:25: `nope` is not a name this scope knows",
        ),
        (
            "module top; real r; localparam int B = $bits(r); endmodule\n",
            "top.sv:1:46: `$bits` requires a fixed-size bit-stream type at elaboration, and this \
             is a real",
        ),
        // In a range bound the subtraction is the typing evaluator's read,
        // so the query inside it is too, and takes that layer's words.
        (
            "module top; real r; wire [$bits(r)-1:0] w; endmodule\n",
            "top.sv:1:33: `$bits` requires a fixed-size bit-stream type at elaboration, and this \
             is a real",
        ),
        (
            "module top; shortreal r; localparam int B = $bits(r); endmodule\n",
            "top.sv:1:51: `$bits` requires a fixed-size bit-stream type at elaboration, and this \
             is a shortreal",
        ),
        // A string has no size of its type: `$bits` reads its value, which a
        // constant expression may not read of a variable (§20.6, §11.2.1).
        (
            "module top; string s; localparam int B = $bits(s); endmodule\n",
            "top.sv:1:48: `s` is a variable: a constant expression may only read parameters, \
             localparams, specparams, genvars and the members of enums",
        ),
        (
            "module top; logic [4:0] v; localparam int BAD = v; endmodule\n",
            "top.sv:1:49: `v` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums",
        ),
        (
            "module top; logic [4:0] v; wire [v:0] w; endmodule\n",
            "top.sv:1:34: `v` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums",
        ),
    ] {
        let found = systemverilog(program);
        assert_eq!(
            problems(&found, Severity::Error),
            [error],
            "{program}\n{}",
            found.render()
        );
    }
    // A declaration whose bounds read the parameter its type sizes is a cycle.
    for program in [
        "module top; parameter W = $bits(n); wire [W-1:0] n; endmodule\n",
        "module top; localparam N = $bits(sized); wire [N-1:0] sized; endmodule\n",
    ] {
        let found = systemverilog(program);
        let errors = problems(&found, Severity::Error);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("is used in its own definition")),
            "{program}\n{}",
            found.render()
        );
    }
}

#[test]
fn specparams_cannot_be_written_through_assignment_or_driver_targets() {
    for statement in [
        "initial D = 4;",
        "initial D[0] <= 1;",
        "initial {r, D[2:1]} = 3;",
        "initial force D = 3;",
        "assign D = 4;",
        "buf g (r, D[0], 1'b1);",
        "tran g (r, D[0]);",
        "driver u (D[0]);",
        "driver u (.D);",
        "driver u (.*);",
    ] {
        let program = format!(
            "module driver(output wire D); endmodule\nmodule top; specparam [7:0] D = 2; reg r; {statement} endmodule"
        );
        let found = systemverilog(&program);
        let diagnostics = problems(&found, Severity::Error);
        assert_eq!(diagnostics.len(), 1, "{program}\n{}", found.render());
        assert!(
            diagnostics[0].contains("`D` is a specparam and cannot be written"),
            "{program}\n{}",
            found.render()
        );
    }
    let found = systemverilog(concat!(
        "module reader(input wire D); endmodule\n",
        "module top; specparam [7:0] D = 2; wire w; reg [7:0] r;\n",
        "  reader u (.D(D[0]));\n",
        "  buf g (w, D[0]);\n",
        "  initial #D r[D] = D;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
}

#[test]
fn process_specparam_operands_can_determine_selects_and_replications() {
    for expression in [
        "w[D:0]",
        "w[7:D]",
        "w[0+:D]",
        "w[7-:D]",
        "{D{1'b1}}",
        "w[D]",
        "w[D+:1]",
    ] {
        let program = format!(
            "module top; specparam [7:0] D = 2; wire [7:0] w; initial $display({expression}); endmodule"
        );
        let found = systemverilog(&program);
        assert!(
            found.diagnostics.is_empty(),
            "{program}\n{}",
            found.render()
        );
        let (_, body) = procedural(&found, "top", 0);
        let mut read = Vec::new();
        references(&found, body, &mut read);
        assert!(
            read.iter().any(|&id| found.design.object(id).name == "D"),
            "{program}"
        );
    }
}

/// A select after a concatenation or after a replication in a process
/// expression lowers to a select of it, as a select after a name does (IEEE
/// 1800-2017 Annex A.8.1, A.8.4; §11.5.1): the operands are read as one
/// unsigned vector (§11.4.12), in a continuous assignment and in a
/// procedural one, as a bit select, a part select and an indexed part
/// select, and under another concatenation. Before, the select was dropped
/// and the operands alone were lowered. Icarus Verilog 13.0 reports a
/// syntax error at each such select; Verilator 5.054 reads them.
#[test]
fn a_select_after_a_concatenation_or_a_replication_is_lowered_in_a_process_expression() {
    let found = systemverilog(concat!(
        "module top(input [3:0] a, b, c, output logic [3:0] y, z, w);\n",
        "  assign y = {a, b}[7:4];\n",
        "  assign z = {a, b}[9+:4];\n",
        "  assign w = {2{a}}[6:3];\n",
        "  initial begin\n",
        "    y = {a, b}[5];\n",
        "    z = {a, b}[c +: 4];\n",
        "    w = { {2{b}}[2:1], 2'b01 }[3:2];\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let (a, b, c) = (
        object(&found, "top.a"),
        object(&found, "top.b"),
        object(&found, "top.c"),
    );
    let number = |found: &Elaborated, id: ExprId| match &expr(found, id).kind {
        Const(Const::Int { value, .. }) => value.to_u128().expect("a known integer"),
        kind => panic!("`{kind:?}` is not an integer constant"),
    };
    // A right-hand side selects from a concatenation of `parts`, or from a
    // replication of one of them, and gives the select it lowers to.
    let selected = |found: &Elaborated, rhs: ExprId, parts: &[iapyx::design::ObjectId]| {
        let ExprKind::Select { base, select } = &expr(found, rhs).kind else {
            panic!("`{}` selects nothing", found.design.expr_text(rhs));
        };
        match parts {
            [one, two] => {
                let Concat(operands) = &expr(found, *base).kind else {
                    panic!("`{}` has no concatenation", found.design.expr_text(*base));
                };
                assert_eq!(refers(found, operands[0]), found.design.object(*one).name);
                assert_eq!(refers(found, operands[1]), found.design.object(*two).name);
            }
            [one] => {
                let Replicate { count, parts } = &expr(found, *base).kind else {
                    panic!("`{}` has no replication", found.design.expr_text(*base));
                };
                assert_eq!(number(found, *count), 2);
                let [part] = parts[..] else {
                    panic!("one operand");
                };
                assert_eq!(refers(found, part), found.design.object(*one).name);
            }
            _ => unreachable!("an operand of a concatenation or of a replication"),
        }
        select.clone()
    };
    let assigns = assigns(&found, "top");
    let [(lhs, y), (.., z), (.., w)] = assigns[..] else {
        panic!("three continuous assignments, found {assigns:?}");
    };
    assert_eq!(refers(&found, lhs), "y");
    assert_eq!(found.design.expr_text(y), "{a, b}[7:4]");
    match selected(&found, y, &[a, b]) {
        Select::Part { left, right } => {
            assert_eq!((number(&found, left), number(&found, right)), (7, 4));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(found.design.expr_text(z), "{a, b}[9 +: 4]");
    match selected(&found, z, &[a, b]) {
        Select::Up { base, width } => {
            assert_eq!((number(&found, base), number(&found, width)), (9, 4));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(found.design.expr_text(w), "{2{a}}[6:3]");
    match selected(&found, w, &[a]) {
        Select::Part { left, right } => {
            assert_eq!((number(&found, left), number(&found, right)), (6, 3));
        }
        other => panic!("{other:?}"),
    }

    let (construct, body) = procedural(&found, "top", 0);
    assert_eq!(construct, Construct::Initial);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a block");
    };
    let [y, z, w] = stmts[..] else {
        panic!("three statements, found {stmts:?}");
    };
    let assigned = |found: &Elaborated, id: StmtId| match &stmt(found, id).kind {
        StmtKind::Assign { lhs, rhs, .. } => (*lhs, *rhs),
        kind => panic!("{kind:?}"),
    };
    let (lhs, rhs) = assigned(&found, y);
    assert_eq!(refers(&found, lhs), "y");
    assert_eq!(found.design.expr_text(rhs), "{a, b}[5]");
    match selected(&found, rhs, &[a, b]) {
        Select::Bit(index) => assert_eq!(number(&found, index), 5),
        other => panic!("{other:?}"),
    }
    let (lhs, rhs) = assigned(&found, z);
    assert_eq!(refers(&found, lhs), "z");
    assert_eq!(found.design.expr_text(rhs), "{a, b}[c +: 4]");
    match selected(&found, rhs, &[a, b]) {
        Select::Up { base, width } => {
            assert_eq!(refers(&found, base), found.design.object(c).name);
            assert_eq!(number(&found, width), 4);
        }
        other => panic!("{other:?}"),
    }
    let (lhs, rhs) = assigned(&found, w);
    assert_eq!(refers(&found, lhs), "w");
    assert_eq!(found.design.stmt_text(w), "w = {{2{b}}[2:1], 2'd1}[3:2];");
    let ExprKind::Select { base, .. } = &expr(&found, rhs).kind else {
        panic!("`{}` selects nothing", found.design.expr_text(rhs));
    };
    let Concat(operands) = &expr(&found, *base).kind else {
        panic!("`{}` is no concatenation", found.design.expr_text(*base));
    };
    let [inner, tail] = operands[..] else {
        panic!("two operands, found {operands:?}");
    };
    let ExprKind::Select { base: repeated, .. } = &expr(&found, inner).kind else {
        panic!("`{}` selects nothing", found.design.expr_text(inner));
    };
    let Replicate { count, parts } = &expr(&found, *repeated).kind else {
        panic!("`{}` is no replication", found.design.expr_text(*repeated));
    };
    assert_eq!(number(&found, *count), 2);
    assert_eq!(parts.len(), 1);
    assert_eq!(refers(&found, parts[0]), "b");
    assert_eq!(number(&found, tail), 1);
}

/// Annex A.8.1 takes one select after a concatenation and after a multiple
/// concatenation, and an lvalue takes none (IEEE 1800-2017 A.8.3; IEEE
/// 1364-2005 A.4.2). A second select and a select after a concatenation or a
/// replication that stands as an assignment target are syntax errors at the
/// bracket, where Verilator 5.054 reports them too; before, each was
/// dropped and the operands alone were read. Read as Verilog-2005, no
/// select follows a concatenation (IEEE 1364-2005 A.8.1), and the first
/// bracket is reported there; Verilator 5.054 reads it in that language
/// too. Icarus Verilog 13.0 reports a syntax error at every select after a
/// concatenation.
#[test]
fn a_second_select_and_a_select_of_an_lvalue_are_syntax_errors() {
    const SECOND: &str = "a second select after a concatenation or a replication";
    for (program, bracket) in [
        (
            "module top; localparam [7:0] B = 8'hA5; localparam X = {B, B}[9:2][3]; endmodule\n",
            "[3];",
        ),
        (
            "module top; localparam [7:0] B = 8'hA5; localparam X = {2{B}}[3:0][1]; endmodule\n",
            "[1];",
        ),
        (
            "module top; wire y = {1'b1, 1'b0}[1:0][0]; endmodule\n",
            "[0];",
        ),
    ] {
        let at = program.find(bracket).unwrap();
        let column = program[..at].rsplit('\n').next().unwrap().chars().count() + 1;
        let found = systemverilog(program);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:1:{column}: {SECOND}")],
            "{program}\n{}",
            found.render()
        );
        assert!(found
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == Code::Syntax));
    }
    // The first select is lowered; the second is not read into the design.
    let found = systemverilog("module top; wire y = {1'b1, 1'b0}[1:0][0]; endmodule\n");
    let [(_, rhs)] = assigns(&found, "top")[..] else {
        panic!("one continuous assignment, {}", found.render());
    };
    assert_eq!(found.design.expr_text(rhs), "{1'd1, 1'd0}[1:0]");

    for (program, bracket, message) in [
        (
            "module top(input [3:0] c); logic [3:0] a, b; assign {a, b}[7:4] = c[7:4]; endmodule\n",
            "[7:4] =",
            "expected `=`, found `[`",
        ),
        (
            "module top(input [3:0] c); logic [3:0] a, b; initial {a, b}[7:4] = c[7:4]; endmodule\n",
            "[7:4] =",
            "expected `;`, found `[`",
        ),
        (
            "module top(input [3:0] c); logic [3:0] a; initial {2{a}}[3] <= c[3]; endmodule\n",
            "[3] <=",
            "expected `;`, found `[`",
        ),
    ] {
        let at = program.find(bracket).unwrap();
        let column = program[..at].rsplit('\n').next().unwrap().chars().count() + 1;
        let found = systemverilog(program);
        let errors = problems(&found, Severity::Error);
        assert!(
            matches!(errors.first(), Some(error) if error == &format!("top.sv:1:{column}: {message}")),
            "{program}\n{}",
            found.render()
        );
    }

    let program =
        "module top(input [3:0] a, b, output [3:0] y); assign y = {a, b}[7:4]; endmodule\n";
    let at = program.find("[7:4]").unwrap();
    let column = program[..at].rsplit('\n').next().unwrap().chars().count() + 1;
    let found = plain(program);
    assert_eq!(
        problems(&found, Severity::Error),
        [format!("top.v:1:{column}: expected `;`, found `[`")],
        "{}",
        found.render()
    );
}

/// `$bits` of a select after a concatenation or after a replication gives
/// the width of the select when a specparam is among the operands (IEEE
/// 1800-2017 Annex A.8.1, A.8.4; §20.6.2). With a specparam the typing
/// answers the query, and it read the select as an operand before: it
/// refused the query after a concatenation and reported a replication as
/// having no concatenation. Verilator 5.054 gives 4, 8 and 1 for the three
/// queries; Icarus Verilog 13.0 reports a syntax error at each.
#[test]
fn bits_of_a_select_after_a_concatenation_reads_its_width_with_a_specparam() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  specparam [7:0] D = 3;\n",
        "  localparam [7:0] B = 8'hA5;\n",
        "  localparam N = $bits({D[0], B}[3:0]), M = $bits({2{D}}[9:2]), P = $bits({B[0], D}[7]);\n",
        "  localparam N_PLAIN = $bits({B[0], B}[3:0]);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, width) in [("N", 4), ("N_PLAIN", 4), ("M", 8), ("P", 1)] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(width, 32, true)),
            "{name}:\n{}",
            found.render()
        );
    }
    for (select, message) in [
        (
            "[2:9]",
            "the left bound of a part-select is on the wrong side of its right bound for the declared direction",
        ),
        (
            "[2+:0]",
            "the width of an indexed part-select shall be positive",
        ),
    ] {
        let program = format!(
            "module top;\n  specparam [7:0] D = 3;\n  localparam N = $bits({{D[0], D}}{select});\nendmodule\n"
        );
        let at = program.find(select).unwrap();
        let column = program[..at].rsplit('\n').next().unwrap().chars().count() + 1;
        let found = systemverilog(&program);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:3:{column}: {message}")],
            "{program}\n{}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "N"), None, "{program}");
    }
}

/// A specparam is not a parameter: no override and no defparam gives it a
/// value. Verilator 5.054 reports both and Icarus Verilog 13.0 accepts both.
#[test]
fn a_specparam_is_not_overridden_by_an_instance_or_a_defparam() {
    for (program, position) in [
        (
            concat!(
                "module leaf; specparam d = 5; endmodule\n",
                "module top; leaf #(.d(1)) u(); endmodule\n",
            ),
            "top.sv:2:20",
        ),
        (
            concat!(
                "module leaf; specparam d = 5; endmodule\n",
                "module top; leaf u(); defparam u.d = 1; endmodule\n",
            ),
            "top.sv:2:32",
        ),
    ] {
        let found = systemverilog(program);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("{position}: no parameter named `d` in `leaf`")],
            "{program}"
        );
    }
}

/// A specparam that reads itself has no value, and a name a scope
/// declares twice is reported once, at its second declaration, as a
/// parameter's is.
#[test]
fn a_cycle_among_specparams_and_a_repeated_name_are_reported() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  specparam a = a;\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:2:17: `a` is used in its own definition".to_owned()],
        "{}",
        found.render()
    );
    let found = systemverilog(concat!(
        "module top;\n",
        "  specparam d = 5;\n",
        "  specparam d = 6;\n",
        "  specparam p = 1;\n",
        "  parameter p = 2;\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:3:13: `d` is declared twice in one scope".to_owned(),
            "top.sv:5:13: `p` is declared twice in one scope".to_owned(),
        ],
        "{}",
        found.render()
    );
}

/// A specparam declaration elaboration does not read is reported where it
/// stands, under its section: the pulse limits of a `PATHPULSE$` specparam,
/// which both references accept and no path here reads. A specparam inside
/// a generate block, and one in an interface or a program, are errors of
/// the design, not unread constructs:
/// `a_specparam_inside_a_generate_block_is_rejected_as_an_invalid_placement`
/// and `a_specparam_in_an_interface_or_a_program_is_rejected_as_an_invalid_placement`.
#[test]
fn a_specparam_that_is_not_read_is_reported_where_it_stands() {
    let program = concat!(
        "module top;\n",
        "  specparam rise = 1, PATHPULSE$ = (1, 2);\n",
        "  specparam PATHPULSE$out$in = (1);\n",
        "  wire w;\n",
        "  assign #rise w = 1;\n",
        "endmodule\n",
    );
    let unread = |what: &str| {
        format!(
            "{what} ({}) is not elaborated yet",
            Section::Specify.citation()
        )
    };
    let expected = [
        format!("top.sv:2:23: {}", unread("a `PATHPULSE$` specparam")),
        format!("top.sv:3:13: {}", unread("a `PATHPULSE$` specparam")),
    ];
    let found = systemverilog(program);
    let errors = problems(&found, Severity::Error);
    let mine: Vec<&String> = errors
        .iter()
        .filter(|error| error.contains("is not elaborated yet") && error.contains("specparam"))
        .collect();
    assert_eq!(
        mine,
        expected.iter().collect::<Vec<_>>(),
        "{program}\n{}",
        found.render()
    );
    assert_eq!(
        found
            .unsupported()
            .filter(|section| *section == Section::Specify)
            .count(),
        expected.len(),
        "{program}\n{}",
        found.render()
    );
    assert!(!found.design.is_complete(), "{program}");
}

/// A specparam is declared in the body of a module or in a specify block
/// (IEEE 1800 §6.20.5 and its Table 6-11), and Annex A.1.6 and A.1.7 give
/// no item of an interface or of a program a specparam declaration. So a
/// specparam there is an error of the design, not a construct elaboration
/// has yet to read: it is an error at each of its assignments, reported
/// once with its definition, in an interface or a program no instance
/// reaches too, directly in a generate region of either, and before the
/// pulse limits of a `PATHPULSE$` specparam are missed. Icarus Verilog
/// 13.0 refuses it in an interface and Verilator 5.054 refuses it in each
/// (`elaboration_differential.rs`). The specparam of a module body in the
/// same design is declared with its value and read by the delay, and an
/// interface or a program that declares none reports nothing of the kind.
#[test]
fn a_specparam_in_an_interface_or_a_program_is_rejected_as_an_invalid_placement() {
    const RULE: &str = "a specparam may not be declared in {}: a specparam is declared in the \
                        body of a module or in a specify block (IEEE 1800 §6.20.5)";
    // A program without its `@`s, and for each the `line:column` where it
    // stood and the name that follows it: the start of each assignment the
    // rule is reported at.
    fn unmark(program: &str) -> (String, Vec<(String, String)>) {
        let mut text = program.to_owned();
        let mut marks = Vec::new();
        let mut from = 0;
        while let Some(at) = text[from..].find('@') {
            let at = from + at;
            let before = &text[..at];
            let position = format!(
                "{}:{}",
                before.matches('\n').count() + 1,
                at - before.rfind('\n').map_or(0, |newline| newline + 1) + 1
            );
            let name: String = text[at + 1..]
                .chars()
                .take_while(|character| {
                    character.is_alphanumeric() || *character == '_' || *character == '$'
                })
                .collect();
            text.remove(at);
            marks.push((position, name));
            from = at;
        }
        (text, marks)
    }
    let rule = |kind: &str| RULE.replace("{}", kind);
    // Each program with an `@` before each assignment of its specparams,
    // and the kind of definition they are declared in.
    for (marked, kind) in [
        (
            concat!(
                "interface itf; specparam @d = 5; endinterface\n",
                "module top; itf i(); endmodule\n",
            ),
            "an interface",
        ),
        (
            concat!(
                "program pg; specparam @d = 5; endprogram\n",
                "module top; pg p(); endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "extern program p();\n",
                "program p(); specparam @d = 1; endprogram\n",
                "module top; endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "module top; specparam legal = 1;\n",
                "  program p; specparam @d = 1; endprogram\n",
                "endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "interface itf;\n",
                "  program p; generate specparam @d = 1; endgenerate endprogram\n",
                "endinterface\n",
                "module top; endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "interface itf; specparam @d = 5, @e = 6; specparam @f = 7; endinterface\n",
                "module top; itf i(); endmodule\n",
            ),
            "an interface",
        ),
        (
            concat!(
                "program pg; specparam @d = 5, @e = 6; specparam @f = 7; endprogram\n",
                "module top; pg p(); endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "interface itf; generate specparam @d = 5; endgenerate endinterface\n",
                "module top; itf i(); endmodule\n",
            ),
            "an interface",
        ),
        (
            concat!(
                "program pg; generate specparam @d = 5; endgenerate endprogram\n",
                "module top; pg p(); endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "interface itf; specparam @PATHPULSE$ = (1, 2); endinterface\n",
                "module top; itf i(); endmodule\n",
            ),
            "an interface",
        ),
        (
            concat!(
                "program pg; specparam @PATHPULSE$ = (1, 2); endprogram\n",
                "module top; pg p(); endmodule\n",
            ),
            "a program",
        ),
    ] {
        let (program, marks) = unmark(marked);
        assert!(
            !marks.is_empty(),
            "each program marks its assignments: {program}"
        );
        let expected: Vec<String> = marks
            .iter()
            .map(|(at, _)| format!("top.sv:{at}: {}", rule(kind)))
            .collect();
        let found = systemverilog(&program);
        assert!(
            found.diagnostics.iter().all(|d| d.code != Code::Syntax),
            "{program}\n{}",
            found.render()
        );
        let errors = problems(&found, Severity::Error);
        let mine: Vec<&String> = errors
            .iter()
            .filter(|error| error.contains("a specparam may not be declared"))
            .collect();
        assert_eq!(
            mine,
            expected.iter().collect::<Vec<_>>(),
            "{program}\n{}",
            found.render()
        );
        // Not a gap: one error of the design per assignment, and nothing
        // of it is reported as a construct not elaborated yet.
        let reported: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic
                    .message
                    .contains("a specparam may not be declared")
            })
            .collect();
        assert_eq!(
            reported.len(),
            expected.len(),
            "{program}\n{}",
            found.render()
        );
        for (diagnostic, (_, name)) in reported.iter().zip(&marks) {
            assert_eq!(diagnostic.code, Code::Parameter, "{program}");
            assert_eq!(diagnostic.section, Some(Section::Specify), "{program}");
            // The error stands at the assignment, from its name.
            let text = found
                .design
                .sources()
                .text(diagnostic.loc.expect("a location"))
                .unwrap_or_default();
            assert!(
                text.starts_with(&format!("{name} =")),
                "{program}: the error is at `{text}`, not at `{name}`"
            );
        }
        assert!(
            found
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == Code::Unsupported)
                .all(|diagnostic| !diagnostic.message.contains("specparam")),
            "{program}\n{}",
            found.render()
        );
        assert!(found.has_errors(), "{program}");
    }
    // The rule is about where the specparam is written, whichever instance
    // reaches its definition: an interface and a program no instance
    // reaches are refused as well.
    let (program, marks) = unmark(concat!(
        "interface itf; specparam @d = 5; endinterface\n",
        "program pg; specparam @e = 6; endprogram\n",
        "module top; wire w; endmodule\n",
    ));
    let found = systemverilog(&program);
    assert_eq!(
        problems(&found, Severity::Error)
            .iter()
            .filter(|error| error.contains("a specparam may not be declared"))
            .cloned()
            .collect::<Vec<_>>(),
        [
            format!("top.sv:{}: {}", marks[0].0, rule("an interface")),
            format!("top.sv:{}: {}", marks[1].0, rule("a program")),
        ],
        "{program}\n{}",
        found.render()
    );
    // A specparam inside a generate block of an interface or a program is
    // the generate block's error, once, as it is in a module.
    let (program, marks) = unmark(concat!(
        "interface itf; if (1) begin : g specparam @d = 7; wire w; end endinterface\n",
        "module top; itf i();\n",
        "  program p; if (0) begin : g specparam @e = 7; end endprogram\n",
        "endmodule\n",
    ));
    let found = systemverilog(&program);
    let generate_errors: Vec<_> = marks
        .iter()
        .map(|(position, _)| {
            format!(
                "top.sv:{position}: a specparam may not be declared inside a generate block: a \
                 specparam is declared in the body of a module or in a specify block \
                 (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5)"
            )
        })
        .collect();
    assert_eq!(
        problems(&found, Severity::Error)
            .iter()
            .filter(|error| error.contains("a specparam may not be declared"))
            .cloned()
            .collect::<Vec<_>>(),
        generate_errors,
        "{program}\n{}",
        found.render()
    );
    // The control: the specparam of a module body is declared with its
    // value, and the delay of the assignment reads it. An interface and a
    // program that declare none report nothing of the kind.
    let found = systemverilog(concat!(
        "interface itf; logic [7:0] bus; endinterface\n",
        "program pg; initial $display(\"pg\"); endprogram\n",
        "module top;\n",
        "  specparam rise = 1;\n",
        "  itf i();\n",
        "  pg p();\n",
        "  wire w;\n",
        "  assign #rise w = 1;\n",
        "endmodule\n",
    ));
    assert!(
        found
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message.ends_with("is not elaborated yet")),
        "{}",
        found.render()
    );
    match &found.design.object(object(&found, "top.rise")).kind {
        ObjKind::Specparam { value, .. } => {
            assert_eq!(value, &Some(Const::int(1, 32, true)), "{}", found.render())
        }
        kind => panic!("`rise` is {kind:?}, not a specparam"),
    }
    let delays: Vec<iapyx::design::Delay> = found
        .design
        .processes_of(instance(&found, "top"))
        .filter_map(|process| match &found.design.process(process).kind {
            ProcessKind::Continuous {
                delay: Some(delay), ..
            } => Some(delay.clone()),
            _ => None,
        })
        .collect();
    let [delay] = delays.as_slice() else {
        panic!(
            "one continuous assignment with a delay:\n{}",
            found.render()
        )
    };
    let [value] = delay.values.as_ref() else {
        panic!("one delay value: {delay:?}")
    };
    assert_eq!(refers(&found, *value), "rise");
}

/// A specparam declared in a specify block is a specparam of the instance,
/// as one of the module body is (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5):
/// it is declared with its value in each instance, takes the type of its
/// expression or of the range its declaration writes, reads the parameters,
/// the localparams and the specparams of the instance, and a delay reads it.
/// A specify block that declares specparams and nothing else is read whole,
/// in the body of a module and written directly in a generate region, in
/// either language. Icarus Verilog 13.0 reads the region too, where Verilator
/// 5.054 refuses it (`elaboration_differential.rs`).
#[test]
fn a_specparam_of_a_specify_block_is_declared_in_each_instance() {
    let found = systemverilog(concat!(
        "module leaf #(parameter W = 4)(input a, output wire b);\n",
        "  specparam body = W + 1;\n",
        "  localparam L = 3;\n",
        "  specify\n",
        "    specparam rise = body * 2, fall = 1.5;\n",
        "    specparam [W - 1:0] k = L;\n",
        "  endspecify\n",
        "  assign #rise b = ~a;\n",
        "endmodule\n",
        "module top;\n",
        "  leaf one(.a(1'b0), .b());\n",
        "  leaf #(.W(6)) two(.a(1'b0), .b());\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let design = &found.design;
    let specparam = |path: &str| match &design.object(object(&found, path)).kind {
        ObjKind::Specparam { value, .. } => (value.clone(), design.object(object(&found, path)).ty),
        kind => panic!("`{path}` is {kind:?}, not a specparam"),
    };
    for (name, rise) in [("top.one", 10), ("top.two", 14)] {
        assert_eq!(
            specparam(&format!("{name}.rise")).0,
            Some(Const::int(rise, 32, true)),
            "{name}"
        );
        let (fall, ty) = specparam(&format!("{name}.fall"));
        assert_eq!(fall, Some(Const::Real(1.5)), "{name}");
        assert_eq!(design.r#type(ty).element, Element::Real, "{name}");
        // The names are those of the instance, after the constants of its body.
        let declared: Vec<String> = names(&found, name)
            .into_iter()
            .filter(|declared| ["body", "L", "rise", "fall", "k"].contains(&declared.as_str()))
            .collect();
        assert_eq!(declared, ["body", "L", "rise", "fall", "k"], "{name}");
        // The delay of the continuous assignment reads the specparam.
        let delays: Vec<iapyx::design::Delay> = design
            .processes_of(instance(&found, name))
            .filter_map(|process| match &design.process(process).kind {
                ProcessKind::Continuous {
                    delay: Some(delay), ..
                } => Some(delay.clone()),
                _ => None,
            })
            .collect();
        let [delay] = delays.as_slice() else {
            panic!(
                "one continuous assignment with a delay:\n{}",
                found.render()
            )
        };
        assert_eq!(refers(&found, delay.values[0]), "rise", "{name}");
    }
    let (k, ty) = specparam("top.one.k");
    assert_eq!(k, Some(Const::int(3, 4, false)));
    assert_eq!(design.r#type(ty).to_string(), "logic [3:0]");
    let (k, ty) = specparam("top.two.k");
    assert_eq!(k, Some(Const::int(3, 6, false)));
    assert_eq!(design.r#type(ty).to_string(), "logic [5:0]");
    // Verilog-2005 declares them the same way (IEEE 1364-2005 §3.12), and a
    // specify block written directly in a generate region belongs to the
    // module, as a specparam of one does.
    for program in [
        "module top; wire w; specify specparam d = 5; endspecify assign #d w = 1; endmodule\n",
        "module top; wire w; generate specify specparam d = 5; endspecify endgenerate assign #d w = 1; endmodule\n",
    ] {
        let found = plain(program);
        assert!(found.diagnostics.is_empty(), "{program}\n{}", found.render());
        assert!(found.design.is_complete(), "{program}");
        match &found.design.object(object(&found, "top.d")).kind {
            ObjKind::Specparam { value, .. } => {
                assert_eq!(value, &Some(Const::int(5, 32, true)), "{program}")
            }
            kind => panic!("`d` is {kind:?}, not a specparam"),
        }
    }
}

/// A specify block declares more than specparams. A path, a system timing
/// check and a pulse style declaration are not read yet, and each is
/// reported where it stands, as a `PATHPULSE$` specparam is, with the section
/// of the specify blocks; the rest of the block and of the design is read.
#[test]
fn the_unread_items_of_a_specify_block_are_reported_where_they_stand() {
    let found = systemverilog(concat!(
        "module top(input a, b, output wire y);\n",
        "  specify\n",
        "    specparam t = 1, PATHPULSE$a$b = (1, 2);\n",
        "    (a => y) = t;\n",
        "    if (b) (a => y) = t;\n",
        "    (b *> y) = (1, 2);\n",
        "    $setup(a, posedge b, t);\n",
        "    $hold(posedge b, a, t);\n",
        "    pulsestyle_onevent y;\n",
        "    showcancelled y;\n",
        "  endspecify\n",
        "  assign y = a & b;\n",
        "endmodule\n",
    ));
    let section =
        " (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5, clause 30, clause 31) is not elaborated yet";
    let unread: Vec<String> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Code::Unsupported)
        .map(|diagnostic| {
            let position = found
                .design
                .position(diagnostic.loc.expect("a location"))
                .expect("a position in the file");
            assert_eq!(diagnostic.section, Some(Section::Specify));
            format!("{position}: {}", diagnostic.message.replace(section, ""))
        })
        .collect();
    assert_eq!(
        unread,
        [
            "top.sv:3:22: a `PATHPULSE$` specparam",
            "top.sv:4:5: a path declaration",
            "top.sv:5:5: a path declaration",
            "top.sv:6:5: a path declaration",
            "top.sv:7:5: a system timing check",
            "top.sv:8:5: a system timing check",
            "top.sv:9:5: a pulse style declaration",
            "top.sv:10:5: a pulse style declaration",
        ]
        .map(str::to_owned),
        "{}",
        found.render()
    );
    // Every error is one of these.
    assert_eq!(
        problems(&found, Severity::Error).len(),
        unread.len(),
        "{}",
        found.render()
    );
    assert!(!found.design.is_complete());
    match &found.design.object(object(&found, "top.t")).kind {
        ObjKind::Specparam { value, .. } => assert_eq!(value, &Some(Const::int(1, 32, true))),
        kind => panic!("`t` is {kind:?}, not a specparam"),
    }
}

/// A specparam of a specify block shares the namespace of the module with
/// the specparams of its body, and gives a parameter, a range bound and a
/// generate condition no value, as one of the body does: a second
/// declaration of its name is an error at the later one, and a constant
/// expression that reads it is an error at the read, as Verilator 5.054
/// refuses it where Icarus Verilog 13.0 warns
/// (`elaboration_differential.rs`).
#[test]
fn a_specparam_of_a_specify_block_shares_the_namespace_and_gives_no_constant_a_value() {
    const READ: &str = "is a specparam: its value is unavailable in this constant expression";
    let found = systemverilog(concat!(
        "module top(input a, output wire y);\n",
        "  specify\n",
        "    specparam t = 1;\n",
        "    (a => y) = t;\n",
        "  endspecify\n",
        "  localparam K = t;\n",
        "  wire [t - 1:0] w;\n",
        "  if (t) begin : g wire v; end\n",
        "  assign y = a;\n",
        "endmodule\n",
    ));
    let mut reads: Vec<String> = problems(&found, Severity::Error)
        .into_iter()
        .filter(|error| error.contains(READ))
        .collect();
    reads.sort();
    assert_eq!(
        reads,
        [
            format!("top.sv:6:18: `t` {READ}"),
            format!("top.sv:7:9: `t` {READ}"),
            format!("top.sv:8:7: `t` {READ}"),
        ],
        "{}",
        found.render()
    );
    // The name is the module's: declared twice, in the body and in a specify
    // block, or as a net and in a specify block, the later one is the error,
    // at the name `@` marks.
    for marked in [
        concat!(
            "module top(input a, output wire y);\n",
            "  specparam t = 1;\n",
            "  specify specparam @t = 2; endspecify\n",
            "  assign y = a;\n",
            "endmodule\n",
        ),
        concat!(
            "module top(input a, output wire y);\n",
            "  wire t;\n",
            "  specify specparam @t = 2; endspecify\n",
            "  assign y = a & ~t;\n",
            "endmodule\n",
        ),
        concat!(
            "module top(input a, output wire y);\n",
            "  specify specparam t = 2; endspecify\n",
            "  wire @t;\n",
            "  assign y = a & ~t;\n",
            "endmodule\n",
        ),
    ] {
        let at = marked.find('@').unwrap();
        let program = marked.replace('@', "");
        let line = program[..at].matches('\n').count() + 1;
        let column = at - program[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        let found = systemverilog(&program);
        let twice: Vec<String> = problems(&found, Severity::Error)
            .into_iter()
            .filter(|error| error.contains("is declared twice"))
            .collect();
        assert_eq!(
            twice,
            [format!(
                "top.sv:{line}:{column}: `t` is declared twice in one scope"
            )],
            "{program}\n{}",
            found.render()
        );
    }
}

/// A specify block is an item of a module (IEEE 1364-2005 A.1.4; IEEE 1800
/// A.1.4), and no item of a generate block is one: the items of a block are
/// `module_or_generate_item`s. A specify block inside a conditional, a case
/// or a loop generate block, a loop nested in a conditional included, is an
/// error at its keyword in both languages, reported once with its
/// definition, in a branch no instance takes and in a module no instance
/// reaches too, as Icarus Verilog 13.0 and Verilator 5.054 refuse it. The
/// specparam it holds adds no report, and the specify block of the module
/// body in the same design is read.
#[test]
fn a_specify_block_inside_a_generate_block_is_rejected_as_an_invalid_placement() {
    const RULE: &str = "a specify block may not be declared inside a generate block: a specify block \
                        is an item of a module (IEEE 1364-2005 A.1.4, A.4.2; IEEE 1800 A.1.4, A.4.2)";
    // A program without its `@`, and the `line:column` where the `@` stood.
    fn unmark(program: &str) -> (String, String) {
        let at = program.find('@').unwrap();
        let line = program[..at].matches('\n').count() + 1;
        let column = at - program[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        (program.replace('@', ""), format!("{line}:{column}"))
    }
    // Verilog-2005 writes a generate construct inside a generate region and
    // declares its genvar before the loop; IEEE 1800 lets a construct stand
    // in the body too.
    for (file, read, region) in [
        (
            "top.v",
            plain as fn(&str) -> Elaborated,
            ("  generate\n", "  endgenerate\n"),
        ),
        ("top.sv", systemverilog, ("", "")),
    ] {
        for block in [
            "    if (1) begin : g @specify specparam d = 7; (a => b) = d; endspecify wire w; end\n",
            "    case (1) 1: begin : c @specify specparam d = 7; endspecify end default: begin wire v; end endcase\n",
            "    genvar i; for (i = 0; i < 2; i = i + 1) begin : l @specify specparam d = 7; endspecify end\n",
            "    genvar i; if (1) begin : g for (i = 0; i < 1; i = i + 1) begin : l @specify specparam d = 7; endspecify end end\n",
        ] {
            let (program, at) = unmark(&format!(
                concat!(
                    "module top(input a, output wire b);\n",
                    "  specparam rise = 1;\n",
                    "  specify specparam inner = 2; endspecify\n",
                    "{}{}    if (1) begin : h wire v; end\n{}",
                    "  wire w;\n",
                    "  assign #rise w = 1;\n",
                    "  assign b = ~a;\n",
                    "endmodule\n",
                ),
                region.0,
                block,
                region.1,
            ));
            let found = read(&program);
            assert_eq!(
                problems(&found, Severity::Error),
                [format!("{file}:{at}: {RULE}")],
                "{program}\n{}",
                found.render()
            );
            assert_eq!(found.diagnostics.len(), 1, "{program}\n{}", found.render());
            let diagnostic = &found.diagnostics[0];
            assert_eq!(diagnostic.code, Code::Parameter, "{program}");
            assert_eq!(diagnostic.section, Some(Section::Specify), "{program}");
            // The error stands at the keyword.
            assert_eq!(
                found
                    .design
                    .sources()
                    .text(diagnostic.loc.expect("a location"))
                    .unwrap_or_default(),
                "specify",
                "{program}"
            );
            assert!(found.unsupported().next().is_none(), "{program}\n{}", found.render());
            assert!(found.has_errors(), "{program}");
            // The control: the specparams of the module body and of its
            // specify block are declared with their values, and the delay of
            // the assignment reads one.
            for (path, value) in [("top.rise", 1), ("top.inner", 2)] {
                match &found.design.object(object(&found, path)).kind {
                    ObjKind::Specparam { value: found, .. } => {
                        assert_eq!(found, &Some(Const::int(value, 32, true)), "{program}")
                    }
                    kind => panic!("`{path}` is {kind:?}, not a specparam"),
                }
            }
            let delays: Vec<iapyx::design::Delay> = found
                .design
                .processes_of(instance(&found, "top"))
                .filter_map(|process| match &found.design.process(process).kind {
                    ProcessKind::Continuous {
                        delay: Some(delay),
                        ..
                    } => Some(delay.clone()),
                    _ => None,
                })
                .collect();
            let [delay] = delays.as_slice() else {
                panic!("one continuous assignment with a delay:\n{}", found.render())
            };
            assert_eq!(refers(&found, delay.values[0]), "rise", "{program}");
        }
    }
    // The rule is about where the block is written, whichever instance
    // reaches its definition: one in a branch no instance takes, and one in
    // a module no instance reaches, are refused as well.
    for marked in [
        concat!(
            "module top;\n",
            "  if (0) begin : h @specify specparam d = 7; endspecify end\n",
            "endmodule\n",
        ),
        concat!(
            "module leaf; if (1) begin : g @specify specparam d = 7; endspecify end endmodule\n",
            "module top; if (0) begin : h leaf u(); end endmodule\n",
        ),
    ] {
        let (program, at) = unmark(marked);
        let found = systemverilog(&program);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:{at}: {RULE}")],
            "{program}\n{}",
            found.render()
        );
        assert!(found
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == Code::Parameter));
    }
}

/// A specify block is inside a generate block wherever a generate region
/// stands between: a region nested in a block does not hide it, whichever
/// branch the condition takes. Icarus Verilog 13.0 refuses the block and
/// Verilator 5.054 refuses the nested region.
#[test]
fn a_specify_block_in_a_generate_region_inside_a_generate_block_is_rejected() {
    for condition in ["1", "0"] {
        let program = format!(
            "module top; if ({condition}) begin : g generate specify specparam d=2; endspecify endgenerate end endmodule\n"
        );
        let found = systemverilog(&program);
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{program}\n{}", found.render());
        assert!(
            errors[0].contains("a specify block may not be declared inside a generate block"),
            "{program}\n{}",
            found.render()
        );
        assert!(errors[0].starts_with("top.sv:1:"), "{errors:?}");
    }
}

/// A specparam a specify block declares binds no order: a delay, a process
/// or a width that reads it may stand before the block (IEEE 1800-2017
/// §6.20.5 asks for the declaration first only of a specparam outside a
/// specify block). A specparam of the body still must come first.
#[test]
fn a_specparam_of_a_specify_block_may_be_read_before_the_block() {
    for statement in [
        "wire w; assign #D w=1;",
        "wire #D w;",
        "wire w; not #(D) gate1(w, 1'b0);",
        "initial #D $display(1);",
        "initial $display(D);",
        "wire w; assign #(D, D) w=1;",
        "leaf #(.K(1)) u(.x(1'b0)); wire w; assign #D w=1;",
    ] {
        let program = format!(
            "module top;\n{statement}\nspecify specparam D=2; endspecify\nendmodule\nmodule leaf #(parameter K=1)(input wire x); endmodule"
        );
        let found = systemverilog(&program);
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .all(|error| !error.contains("before its specparam declaration")),
            "{program}\n{}",
            found.render()
        );
        assert!(!found.has_errors(), "{program}\n{}", found.render());
    }
    // The control: the body's own specparam still must come first.
    let found = systemverilog("module top; wire w; assign #D w=1; specparam D=2; endmodule\n");
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:1:29: `D` is used before its specparam declaration"],
        "{}",
        found.render()
    );
}

/// The scalar `PATHPULSE$` specparam is the global pulse limit (IEEE
/// 1800-2017 §30.7.1): it is reported at its name, alone and beside a path.
#[test]
fn a_scalar_pathpulse_specparam_is_reported_where_it_stands() {
    for (program, expected) in [
        (
            "module top; specify specparam PATHPULSE$ = 3; endspecify endmodule\n",
            vec!["top.sv:1:31: a `PATHPULSE$` specparam"],
        ),
        (
            "module top(input a, output y);\nspecify\nspecparam PATHPULSE$ = 3;\n(a => y) = 1;\nendspecify\nendmodule\n",
            vec!["top.sv:3:11: a `PATHPULSE$` specparam", "top.sv:4:1: a path declaration"],
        ),
        (
            "module top; specparam PATHPULSE$a$b = 3; endmodule\n",
            vec!["top.sv:1:23: a `PATHPULSE$` specparam"],
        ),
    ] {
        let found = systemverilog(program);
        let section =
            " (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5, clause 30, clause 31) is not elaborated yet";
        let reported: Vec<String> = problems(&found, Severity::Error)
            .into_iter()
            .map(|error| error.replace(section, ""))
            .collect();
        assert_eq!(reported, expected, "{program}\n{}", found.render());
        assert!(
            found
                .design
                .objects()
                .iter()
                .all(|object| !object.name.starts_with("PATHPULSE$")),
            "{program}"
        );
    }
}

/// A specify block is an item of a module (IEEE 1364-2005 A.1.4; IEEE 1800
/// A.1.4), and no item of an interface or of a program is one (IEEE 1800
/// A.1.6 and A.1.7). One declared there is an error of the design at its
/// keyword, reported once with its definition, in a definition no instance
/// reaches too, directly in a generate region of either, and a program that
/// follows its extern declaration or is nested in a module or an interface.
/// Verilator 5.054 refuses it in each; Icarus Verilog 13.0 refuses it in an
/// interface and reads it in a program, where the standard is with Verilator
/// (`elaboration_differential.rs`). The specparam it holds adds no report.
#[test]
fn a_specify_block_in_an_interface_or_a_program_is_rejected_as_an_invalid_placement() {
    const RULE: &str =
        "a specify block may not be declared in {}: a specify block is an item of a \
                        module (IEEE 1800 A.1.4, A.1.6, A.1.7)";
    // A program without its `@`s, and for each the `line:column` where it
    // stood: the keyword of a specify block.
    fn unmark(program: &str) -> (String, Vec<String>) {
        let mut text = program.to_owned();
        let mut marks = Vec::new();
        let mut from = 0;
        while let Some(at) = text[from..].find('@') {
            let at = from + at;
            let before = &text[..at];
            marks.push(format!(
                "{}:{}",
                before.matches('\n').count() + 1,
                at - before.rfind('\n').map_or(0, |newline| newline + 1) + 1
            ));
            text.remove(at);
            from = at;
        }
        (text, marks)
    }
    let rule = |kind: &str| RULE.replace("{}", kind);
    // Each program with an `@` before the keyword of each specify block, and
    // the kind of definition it is declared in.
    for (marked, kind) in [
        (
            concat!(
                "interface itf; logic a, b; @specify specparam d = 5; (a => b) = d; endspecify endinterface\n",
                "module top; itf i(); endmodule\n",
            ),
            "an interface",
        ),
        (
            concat!(
                "program pg(input logic a, output logic b); @specify specparam d = 5; (a => b) = d; endspecify endprogram\n",
                "module top; logic a, b; pg p(.a(a), .b(b)); endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "extern program p();\n",
                "program p(); @specify specparam d = 1; endspecify endprogram\n",
                "module top; endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "module top; specparam legal = 1;\n",
                "  program p; @specify specparam d = 1; endspecify endprogram\n",
                "endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "interface itf;\n",
                "  program p; generate @specify specparam d = 1; endspecify endgenerate endprogram\n",
                "endinterface\n",
                "module top; endmodule\n",
            ),
            "a program",
        ),
        (
            concat!(
                "interface itf; @specify specparam d = 5; endspecify @specify specparam e = 6; endspecify endinterface\n",
                "module top; wire w; endmodule\n",
            ),
            "an interface",
        ),
    ] {
        let (program, marks) = unmark(marked);
        let found = systemverilog(&program);
        let expected: Vec<String> = marks.iter().map(|at| format!("top.sv:{at}: {}", rule(kind))).collect();
        let mine: Vec<String> = problems(&found, Severity::Error)
            .into_iter()
            .filter(|error| error.contains("a specify block may not be declared"))
            .collect();
        assert_eq!(mine, expected, "{program}\n{}", found.render());
        // Not a gap: one error of the design per block, at its keyword, and
        // nothing of the block is reported as a construct not elaborated yet.
        let reported: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.contains("a specify block may not be declared"))
            .collect();
        assert_eq!(reported.len(), marks.len(), "{program}\n{}", found.render());
        for (diagnostic, at) in reported.iter().zip(&marks) {
            assert_eq!(diagnostic.code, Code::Parameter, "{program}");
            assert_eq!(diagnostic.section, Some(Section::Specify), "{program}");
            let text = found
                .design
                .sources()
                .text(diagnostic.loc.expect("a location"))
                .unwrap_or_default();
            assert!(text.starts_with("specify"), "{program} at {at}: the error is at `{text}`");
        }
        assert!(
            found
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == Code::Unsupported)
                .all(|diagnostic| !diagnostic.message.contains("specify")
                    && !diagnostic.message.contains("specparam")),
            "{program}\n{}",
            found.render()
        );
        assert!(found.has_errors(), "{program}");
    }
    // The control: a module with a specify block, an interface and a program
    // without one report nothing of the kind.
    let found = systemverilog(concat!(
        "interface itf; logic [7:0] bus; endinterface\n",
        "program pg; initial $display(\"pg\"); endprogram\n",
        "module top;\n",
        "  specify specparam rise = 1; endspecify\n",
        "  itf i();\n",
        "  pg p();\n",
        "  wire w;\n",
        "  assign #rise w = 1;\n",
        "endmodule\n",
    ));
    assert!(
        found
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message.ends_with("is not elaborated yet")),
        "{}",
        found.render()
    );
    match &found.design.object(object(&found, "top.rise")).kind {
        ObjKind::Specparam { value, .. } => {
            assert_eq!(value, &Some(Const::int(1, 32, true)), "{}", found.render())
        }
        kind => panic!("`rise` is {kind:?}, not a specparam"),
    }
}
/// generate block, a loop nested in a conditional included, is an error at
/// its declaration in both languages, as Icarus Verilog 13.0 and Verilator
/// 5.054 refuse it, and so is one in a branch or a module no instance
/// reaches. It is not a construct elaboration has yet to read: the
/// specparam of the module body in the same design is declared with its
/// value and read by the delay, a generate block that declares none reports
/// nothing, and a specparam written directly in a generate region is a
/// specparam of the module, as before.
#[test]
fn a_specparam_inside_a_generate_block_is_rejected_as_an_invalid_placement() {
    const RULE: &str = "a specparam may not be declared inside a generate block: a specparam is \
                        declared in the body of a module or in a specify block \
                        (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5)";
    // A program without its `@`, and the `line:column` where the `@` stood.
    fn unmark(program: &str) -> (String, String) {
        let at = program.find('@').unwrap();
        let line = program[..at].matches('\n').count() + 1;
        let column = at - program[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        (program.replace('@', ""), format!("{line}:{column}"))
    }
    // Verilog-2005 writes a generate construct inside a generate region and
    // declares its genvar before the loop; IEEE 1800 lets a construct stand
    // in the body too.
    for (file, read, region) in [
        (
            "top.v",
            plain as fn(&str) -> Elaborated,
            ("  generate\n", "  endgenerate\n"),
        ),
        ("top.sv", systemverilog, ("", "")),
    ] {
        for block in [
            "    if (1) begin : g specparam @d = 7; wire w; end\n",
            "    case (1) 1: begin : c specparam @d = 7; wire w; end default: begin wire v; end endcase\n",
            "    genvar i; for (i = 0; i < 2; i = i + 1) begin : l specparam @d = 7; wire w; end\n",
            "    genvar i; if (1) begin : g for (i = 0; i < 1; i = i + 1) begin : l specparam @d = 7; wire w; end end\n",
        ] {
            let (program, at) = unmark(&format!(
                concat!(
                    "module top;\n",
                    "  specparam rise = 1;\n",
                    "{}{}    if (1) begin : h wire v; end\n{}",
                    "  wire w;\n",
                    "  assign #rise w = 1;\n",
                    "endmodule\n",
                ),
                region.0,
                block,
                region.1,
            ));
            let found = read(&program);
            assert_eq!(
                problems(&found, Severity::Error),
                [format!("{file}:{at}: {RULE}")],
                "{program}\n{}",
                found.render()
            );
            assert_eq!(found.diagnostics.len(), 1, "{program}\n{}", found.render());
            let diagnostic = &found.diagnostics[0];
            assert_eq!(diagnostic.code, Code::Parameter, "{program}");
            assert_eq!(diagnostic.section, Some(Section::Specify), "{program}");
            assert!(found.unsupported().next().is_none(), "{program}\n{}", found.render());
            assert!(found.has_errors(), "{program}");
            // The control: the specparam of the module body is declared
            // with its value, and the delay of the assignment reads it.
            match &found.design.object(object(&found, "top.rise")).kind {
                ObjKind::Specparam { value, .. } => {
                    assert_eq!(value, &Some(Const::int(1, 32, true)), "{program}")
                }
                kind => panic!("`rise` is {kind:?}, not a specparam"),
            }
            let delays: Vec<iapyx::design::Delay> = found
                .design
                .processes_of(instance(&found, "top"))
                .filter_map(|process| match &found.design.process(process).kind {
                    ProcessKind::Continuous {
                        delay: Some(delay),
                        ..
                    } => Some(delay.clone()),
                    _ => None,
                })
                .collect();
            let [delay] = delays.as_slice() else {
                panic!("one continuous assignment with a delay:\n{}", found.render())
            };
            let [value] = delay.values.as_ref() else {
                panic!("one delay value: {delay:?}")
            };
            assert_eq!(refers(&found, *value), "rise", "{program}");
            // A generate block that declares no specparam is unchanged.
            assert!(
                matches!(found.design.find("top.h"), Some(Found::Scope(_))),
                "{program}\n{}",
                found.render()
            );
        }
    }
    // The rule is about where the specparam is written, whichever branch an
    // instance takes: an untaken branch, an arm no selector picks, a loop
    // that runs no iteration and a module no instance reaches are refused
    // as well.
    for program in [
        concat!(
            "module top;\n",
            "  if (1) begin : t wire w; end else begin : e specparam @d = 7; end\n",
            "endmodule\n",
        ),
        concat!(
            "module top;\n",
            "  case (1) 1: begin : c wire w; end default: begin specparam @d = 7; end endcase\n",
            "endmodule\n",
        ),
        concat!(
            "module top;\n",
            "  genvar i; for (i = 0; i < 0; i = i + 1) begin : l specparam @d = 7; end\n",
            "endmodule\n",
        ),
        concat!(
            "module leaf; if (1) begin : g specparam @d = 7; end endmodule\n",
            "module top; if (0) begin : h leaf u(); end endmodule\n",
        ),
    ] {
        let (program, at) = unmark(program);
        let found = systemverilog(&program);
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:{at}: {RULE}")],
            "{program}\n{}",
            found.render()
        );
        assert_eq!(found.diagnostics.len(), 1, "{program}\n{}", found.render());
        assert_eq!(found.diagnostics[0].code, Code::Parameter, "{program}");
    }
    // A specparam in a bare generate region belongs to the module, as a
    // parameter of one does; Icarus Verilog 13.0 reads it and Verilator
    // 5.054 reports a syntax error (`elaboration_differential.rs`).
    let found = systemverilog(concat!(
        "module top;\n",
        "  generate specparam d = 5; endgenerate\n",
        "  wire w;\n",
        "  assign #d w = 1;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    match &found.design.object(object(&found, "top.d")).kind {
        ObjKind::Specparam { value, .. } => {
            assert_eq!(value, &Some(Const::int(5, 32, true)), "{}", found.render())
        }
        kind => panic!("`d` is {kind:?}, not a specparam"),
    }
}

/// A constant function runs where a constant expression calls it, with the
/// parameters of the instance: its arguments are read where the call is
/// written, and the names of its body where the function was declared
/// (IEEE 1364-2005 §10.3.5; IEEE 1800 §13.4).
#[test]
fn a_constant_function_runs_with_the_parameters_of_each_instance() {
    let top = concat!(
        "module leaf #(parameter W = 4, localparam N = width(W), localparam M = twice(N)) ();\n",
        "  function integer width(input integer w);\n",
        "    integer bits;\n",
        "    begin\n",
        "      bits = 0;\n",
        "      while (w > 0) begin w = w / 2; bits = bits + 1; end\n",
        "      width = bits;\n",
        "    end\n",
        "  endfunction\n",
        "  function integer twice(input integer v);\n",
        "    twice = v * 2 + BIAS;\n",
        "  endfunction\n",
        "  localparam BIAS = 1;\n",
        "endmodule\n",
        "module top;\n",
        "  parameter K = 9;\n",
        "  function integer twice(input integer v);\n",
        "    twice = v * 2;\n",
        "  endfunction\n",
        "  parameter P = 1;\n",
        "  function integer add(input integer a, input integer b);\n",
        "    add = a + b + P;\n",
        "  endfunction\n",
        "  localparam K2 = 3;\n",
        "  if (P) begin : blk\n",
        "    localparam L = 4;\n",
        "    localparam R = add(L, K2);\n",
        "  end\n",
        "  leaf a();\n",
        "  leaf #(twice(K)) b();\n",
        "endmodule\n",
    );
    let found = systemverilog(top);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let value = |path: &str| match &found.design.object(object(&found, path)).kind {
        ObjKind::Param { value, .. } => value.clone(),
        other => panic!("`{path}` is {other:?}"),
    };
    let integer = |n: u64| Some(Const::int(n, 32, true));
    // The default: `width(4)` makes three bits, and `twice(3)` seven.
    assert_eq!(value("top.a.N"), integer(3));
    assert_eq!(value("top.a.M"), integer(7));
    // The override is `top`'s `twice`, read with `K`: eighteen, of which
    // `width` makes five bits; `twice(5)` is `leaf`'s, with `leaf`'s `BIAS`.
    assert_eq!(value("top.b.W"), integer(18));
    assert_eq!(value("top.b.N"), integer(5));
    assert_eq!(value("top.b.M"), integer(11));
    // Inside a generate block the arguments read the block's own `L`, and
    // the body's free names the module's `P`.
    assert_eq!(value("top.blk.R"), integer(8));
}

/// A constant function is called wherever a constant is needed: by a
/// `defparam`, inside a generate block, on an array and a real argument, and
/// recursively.
#[test]
fn a_constant_function_runs_from_a_defparam_inside_a_block_and_on_an_array() {
    let found = systemverilog(concat!(
        "module leaf #(parameter P = 1, localparam Q = P * 2) ();\n",
        "endmodule\n",
        "module top;\n",
        "  parameter P = 1;\n",
        "  parameter logic [7:0] A [3:0] = '{1, 2, 3, 4};\n",
        "  localparam S = total(A);\n",
        "  localparam real R = half(3.0);\n",
        "  localparam F = fact(5);\n",
        "  function integer total(input logic [7:0] v [3:0]);\n",
        "    integer i, t;\n",
        "    begin t = 0; for (i = 0; i < 4; i = i + 1) t = t + v[i]; total = t; end\n",
        "  endfunction\n",
        "  function real half(input real x);\n",
        "    half = x / 2.0;\n",
        "  endfunction\n",
        "  function integer fact(input integer n);\n",
        "    if (n <= 1) fact = 1; else fact = n * fact(n - 1);\n",
        "  endfunction\n",
        "  function integer twice(input integer v);\n",
        "    twice = v * 2;\n",
        "  endfunction\n",
        "  if (P) begin : blk\n",
        "    localparam K = 3;\n",
        "    localparam B = twice(K);\n",
        "  end\n",
        "  leaf u();\n",
        "  defparam u.P = twice(5);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let design = &found.design;
    let value = |path: &str| match &design.object(object(&found, path)).kind {
        ObjKind::Param { value, .. } => value.clone(),
        other => panic!("`{path}` is {other:?}"),
    };
    assert_eq!(value("top.S"), Some(Const::int(10, 32, true)));
    assert_eq!(value("top.R"), Some(Const::Real(1.5)));
    assert_eq!(value("top.F"), Some(Const::int(120, 32, true)));
    assert_eq!(value("top.blk.B"), Some(Const::int(6, 32, true)));
    assert_eq!(value("top.u.P"), Some(Const::int(10, 32, true)));
    assert_eq!(value("top.u.Q"), Some(Const::int(20, 32, true)));
}

#[test]
fn a_constant_function_cannot_be_declared_inside_a_generate_block() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  function integer identity(input integer v); identity = v; endfunction\n",
        "  if (1) begin : blk\n",
        "    function integer inner(input integer v); inner = v; endfunction\n",
        "    localparam A = inner(1);\n",
        "    localparam B = identity(inner(2));\n",
        "  end\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    for location in ["top.sv:5:20", "top.sv:6:29"] {
        assert!(
            has(
                &errors,
                &format!(
                    "{location}: a constant function may not be declared inside a generate block"
                )
            ),
            "{}",
            found.render()
        );
    }
    assert!(!found.design.is_complete());
}

#[test]
fn a_constant_call_respects_shadowing_in_arguments_and_callees() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam P = 2;\n",
        "  function integer id(input integer v); id = v; endfunction\n",
        "  function integer hidden(input integer v); hidden = v; endfunction\n",
        "  localparam good = hidden(id(1));\n",
        "  if (1) begin : blk\n",
        "    wire [7:0] P;\n",
        "    localparam hidden = 4;\n",
        "    localparam A = id(P);\n",
        "    localparam B = hidden(1);\n",
        "    localparam C = id(hidden(1));\n",
        "  end\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    for message in [
        "top.sv:9:23: `P` is a variable",
        "top.sv:10:20: `hidden` is a value of type",
        "top.sv:11:23: `hidden` is a value of type",
    ] {
        assert!(has(&errors, message), "{}", found.render());
    }
    assert_eq!(errors.len(), 3, "{}", found.render());
    for name in ["top.blk.A", "top.blk.B", "top.blk.C"] {
        assert!(matches!(
            &found.design.object(object(&found, name)).kind,
            ObjKind::Param { value: None, .. }
        ));
    }
}

/// A named generate block declares its name in the scope it is written in,
/// so a constant call of that name there does not reach a function of an
/// enclosing scope (IEEE 1800 §27.4, §27.5, §23.9, §23.8.1). Icarus Verilog
/// 13.0 reads the function for the loop spelling; Verilator 5.054 rejects the
/// call as elaboration does, which is the disagreement the "Where the
/// references disagree" table of `docs/elaboration-coverage.md` records for a
/// named loop generate block beside the call. For the `if`, `case` and
/// `else if` spellings, both references reject the call too.
#[test]
fn named_generate_blocks_shadow_constant_functions_in_their_enclosing_scope() {
    for block in [
        "if (1) begin : width wire q; end",
        "case (1) 1: begin : width wire q; end endcase",
        "for (genvar i = 0; i < 1; i++) begin : width wire q; end",
        "if (0) begin : other end else if (1) begin : width wire q; end",
    ] {
        let found = systemverilog(&format!(
            "module top;
  function int width(input int x); return x; endfunction
  localparam Good = width(9);
  if (1) begin : outer
    localparam W = width(7);
    {block}
  end
endmodule"
        ));
        assert_eq!(
            problems(&found, Severity::Error),
            ["top.sv:5:20: `width` is not a function this scope knows"],
            "{block}: {}",
            found.render()
        );
        assert!(matches!(
            &found.design.object(object(&found, "top.outer.W")).kind,
            ObjKind::Param { value: None, .. }
        ));
    }
    // A block one level deeper belongs to that child, so width() remains
    // visible: §27.5 directly nests a conditional construct in a conditional
    // one only, so the `if (1)` holding the loop is a scope of its own. Both
    // references accept the call.
    let found = systemverilog(
        "module top;
  function int width(input int x); return x; endfunction
  if (1) begin : outer
    if (1) for (genvar i = 0; i < 1; i++) begin : width wire q; end
    localparam W = width(7);
  end
endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(matches!(
        &found.design.object(object(&found, "top.outer.W")).kind,
        ObjKind::Param { value: Some(value), .. } if *value == Const::int(7, 32, true)
    ));
}

#[test]
fn an_explicit_input_starts_a_new_constant_function_port_type() {
    for (ports, width) in [
        ("input integer a, input b, c", 1),
        ("input integer a, b, c", 5),
        ("input integer a, input logic b, c", 1),
    ] {
        let found = systemverilog(&format!(
            "module top;
  function automatic integer f({ports}); return b | c; endfunction
  localparam N = f(0, 4, 4);
  wire [N:0] w;
endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{ports}: {}", found.render());
        assert!(found.design.is_complete(), "{ports}: {}", found.render());
        let wire = found.design.object(object(&found, "top.w"));
        assert_eq!(found.design.r#type(wire.ty).width(), Some(width), "{ports}");
    }
}

#[test]
fn named_procedural_blocks_shadow_functions_in_the_scope_that_declares_them() {
    for (process, hides) in [
        ("initial begin : width end", true),
        ("always @(*) begin : width end", true),
        ("initial fork : width join", true),
        ("initial begin if (1) begin : width end end", true),
        ("initial begin : outer_proc begin : width end end", false),
        ("initial begin integer i; begin : width end end", false),
        ("initial for (int i=0; i<1; i++) begin : width end", false),
    ] {
        let found = systemverilog(&format!(
            "module top;
  function int width(input int x); return x; endfunction
  localparam Good = width(1);
  if (1) begin : g
    {process}
    localparam N = width(3);
  end
endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(
            has(
                &errors,
                "top.sv:6:20: `width` is not a function this scope knows"
            ),
            hides,
            "{process}: {}",
            found.render()
        );
        let expected = (!hides).then(|| Const::int(3, 32, true));
        assert!(
            matches!(
                &found.design.object(object(&found, "top.g.N")).kind,
                ObjKind::Param { value, .. } if *value == expected
            ),
            "{process}: {}",
            found.render()
        );
    }
}

#[test]
fn invalid_constant_function_bodies_are_rejected_on_untaken_paths() {
    for (statement, column, message) in [
        ("f <= 1;", 17, "a nonblocking assignment"),
        ("fork f = 1; join", 17, "a parallel block"),
        ("f = v;", 21, "`v` is a variable"),
        ("f = top.Q;", 21, "shall not read a hierarchical name"),
        ("v = x;", 17, "shall only assign its own variables"),
        ("top.v = x;", 17, "shall not assign a hierarchical name"),
        ("f = $size(v, v);", 30, "`v` is a variable"),
        ("f = x ? x : v;", 29, "`v` is a variable"),
    ] {
        let found = systemverilog(&format!(
            "module top;
  integer v;
  localparam Q = 2;
  function automatic int f(input int x);
    if (x == 0) {statement} else f = x;
  endfunction
  localparam N = f(4);
endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{statement}: {}", found.render());
        assert!(
            errors[0].starts_with(&format!("top.sv:5:{column}: ")),
            "{statement}: {}",
            found.render()
        );
        assert!(
            errors[0].contains(message),
            "{statement}: {}",
            found.render()
        );
        assert!(matches!(
            &found.design.object(object(&found, "top.N")).kind,
            ObjKind::Param { value: None, .. }
        ));
    }
}

#[test]
fn names_and_call_signatures_are_checked_in_untaken_branches() {
    for (expr, column, message) in [
        ("missing", 21, "`missing` is not a name"),
        ("missing(x)", 21, "`missing` is not a function"),
        ("Q(x)", 21, "`Q` names a declaration that is not a function"),
        ("id(x, x)", 21, "`id` takes at most 1 argument"),
        ("id(.typo(x))", 24, "`id` has no argument named `typo`"),
        ("id(.v())", 21, "the argument `v` of `id` has no default"),
        ("$bits(missing)", 27, "`missing` is not a name"),
        ("$bits(id(x, x))", 27, "`id` takes at most 1 argument"),
    ] {
        let found = systemverilog(&format!(
            "module top;
  localparam Q = 3;
  function automatic int id(input int v); return v; endfunction
  function automatic int f(input int x);
    if (x == 0) f = {expr}; else f = x;
  endfunction
  localparam N = f(4), GOOD = id(2);
endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{expr}: {}", found.render());
        assert!(
            errors[0].starts_with(&format!("top.sv:5:{column}: {message}")),
            "{expr}: {}",
            found.render()
        );
        assert!(matches!(
            &found.design.object(object(&found, "top.N")).kind,
            ObjKind::Param { value: None, .. }
        ));
    }
}

#[test]
fn disable_exits_the_named_block_of_a_constant_function() {
    let found = systemverilog(
        "module top;
  function automatic int f(input int x);
    begin : work
      f = x;
      repeat (1) begin : inner
        if (x == 0) disable work;
        if (x == 1) disable work.inner;
        f += 1;
      end
      f += 1;
    end
    f += 10;
  endfunction
  localparam A = f(4), B = f(0), C = f(1);
endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [("top.A", 16), ("top.B", 10), ("top.C", 12)] {
        assert!(matches!(&found.design.object(object(&found, name)).kind,
            ObjKind::Param { value: Some(value), .. } if *value == Const::int(expected, 32, true)));
    }
}

#[test]
fn disabling_a_function_is_rejected_even_on_an_untaken_path() {
    for argument in [0, 4] {
        let found = systemverilog(&format!(
            "module top;
  function automatic int f(input int x);
    begin : work
      if (x == 0) disable f;
      f = x + 1;
    end
  endfunction
  localparam N = f({argument});
endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(
            errors,
            ["top.sv:4:19: `disable` in a constant function must target an enclosing named block"],
            "{}",
            found.render()
        );
        assert!(matches!(
            &found.design.object(object(&found, "top.N")).kind,
            ObjKind::Param { value: None, .. }
        ));
    }
}

#[test]
fn checking_untaken_paths_respects_local_scopes_and_does_not_evaluate_them() {
    let found = systemverilog(
        "module top;
  integer v;
  function automatic int f(input int x = N);
    if (x == 0) begin : unused
      int v = 3;
      for (int i = 0; i < x; i++) v += i;
      return v + N;
    end
    if (x == 1) return f(.x(N));
    if (x == 2) return f();
    return x + $bits(v);
  endfunction
  localparam N = f(4);
endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert!(matches!(&found.design.object(object(&found, "top.N")).kind,
        ObjKind::Param { value: Some(value), .. } if *value == Const::int(36, 32, true)));

    let found = systemverilog(
        "module top;
  integer v;
  function automatic int f(input int x);
    if (x == 0) begin int v; return v; end
    if (x == 1) return v;
    return x;
  endfunction
  localparam N = f(4);
endmodule",
    );
    assert!(
        has(
            &problems(&found, Severity::Error),
            "top.sv:5:24: `v` is a variable"
        ),
        "{}",
        found.render()
    );
}

#[test]
fn timing_controls_in_untaken_function_statements_are_reported_at_the_control() {
    for (statement, column, what) in [
        ("#1 f = 4;", 17, "timing control"),
        ("@(x) f = 4;", 17, "timing control"),
        ("##1 f = 4;", 17, "timing control"),
        ("f = #1 4;", 21, "timing control"),
        ("wait (x) f = 4;", 17, "wait"),
    ] {
        let found = systemverilog(&format!(
            "module top;
  function automatic int f(input int x);
    if (x == 0) {statement} else f = x;
  endfunction
  localparam W = f(7);
endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(
            errors,
            [format!(
                "top.sv:3:{column}: a {what} in a constant function"
            )],
            "{statement}: {}",
            found.render()
        );
        assert!(matches!(
            &found.design.object(object(&found, "top.W")).kind,
            ObjKind::Param { value: None, .. }
        ));
    }
}

#[test]
fn constant_calls_require_input_ports_including_in_nested_calls() {
    for direction in ["output", "inout", "ref", "input"] {
        let found = systemverilog(&format!(
            "module top;
  function automatic int f(int a, {direction} int x, y);
    return a + x + y;
  endfunction
  function automatic int wrap(); return f(1, 2, 3); endfunction
  localparam Direct = f(1, 2, 3), Nested = wrap();
endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        if direction == "input" {
            assert!(errors.is_empty(), "{}", found.render());
        } else {
            let expected = format!(
                "top.sv:2:35: constant function `f` requires input ports (`x` is `{direction}`)"
            );
            assert!(has(&errors, &expected), "{}", found.render());
        }
        for name in ["top.Direct", "top.Nested"] {
            let expected = (direction == "input").then(|| Const::int(6, 32, true));
            assert!(
                matches!(
                    &found.design.object(object(&found, name)).kind,
                    ObjKind::Param { value, .. } if *value == expected
                ),
                "{direction} {name}: {}",
                found.render()
            );
        }
    }
}

#[test]
fn parameter_overrides_agree_on_functions_used_in_the_final_hierarchy() {
    for instance in [
        "leaf #(.ENABLE(0)) inst();",
        "leaf inst(); defparam inst.ENABLE = 0;",
    ] {
        let found = systemverilog(&format!(
            "module leaf #(parameter ENABLE = 1);
  function int unused(input int x); #1 unused = x; endfunction
  if (ENABLE) begin : blk localparam W = unused(1); end
endmodule
module top; {instance} endmodule"
        ));
        assert_eq!(
            problems(&found, Severity::Error),
            [format!(
                "top.sv:2:3: a function declaration ({}) is not elaborated yet",
                Section::TasksFunctions.citation()
            )],
            "{instance}: {}",
            found.render()
        );
        assert!(found.design.find("top.inst.blk").is_none());
    }
}

#[test]
fn effective_defparams_keep_the_functions_used_to_resolve_them() {
    let found = systemverilog(
        "module leaf #(parameter W = width(), parameter [W-1:0] P = 0);
  function int width(); return 4; endfunction
endmodule
module top #(parameter ORIGINAL = seed());
  function int seed(); return 2; endfunction
  function int idx(); return 1; endfunction
  function int scale(input int n); return 3*n; endfunction
  function int superseded(); return 4; endfunction
  leaf inst[1:0]();
  defparam inst[1].W = 8, inst[0].W = 8;
  defparam inst[1].P = superseded();
  defparam inst[idx()].P = scale(ORIGINAL);
  defparam ORIGINAL = 0;
endmodule",
    );
    assert_eq!(
        problems(&found, Severity::Error),
        [format!(
            "top.sv:8:3: a function declaration ({}) is not elaborated yet",
            Section::TasksFunctions.citation()
        )],
        "{}",
        found.render()
    );
    assert!(matches!(
        &found.design.object(object(&found, "top.inst[1].P")).kind,
        ObjKind::Param { value: Some(value), .. } if value == &Const::int(6, 8, false)
    ));
}

#[test]
fn declaration_bounds_use_constant_functions_in_the_owning_instance() {
    let found = systemverilog(concat!(
        "module leaf #(parameter W = 0);\n",
        "  function integer width(input integer v); width = v + W; endfunction\n",
        "  if (W) begin : blk\n",
        "    localparam K = 3;\n",
        "    wire [width(K)-1:0] bus;\n",
        "    wire arrayed [0:width(K)-1];\n",
        "  end\n",
        "endmodule\n",
        "module top;\n",
        "  leaf inactive();\n",
        "  leaf #(1) a();\n",
        "  leaf #(3) b();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let ty = |path| {
        found
            .design
            .r#type(found.design.object(object(&found, path)).ty)
    };
    assert_eq!(ty("top.a.blk.bus").width(), Some(4));
    assert_eq!(ty("top.b.blk.bus").width(), Some(6));
    assert_eq!(ty("top.a.blk.arrayed").unpacked, [Dim::new(0, 3)]);
    assert_eq!(ty("top.b.blk.arrayed").unpacked, [Dim::new(0, 5)]);
}

#[test]
fn constant_function_arguments_see_complete_types_in_the_declaration_scope() {
    let found = systemverilog(concat!(
        "module leaf #(parameter W = 8)(input logic [W-1:0] port_a, port_b,\n",
        "  input logic scalar_port, input logic [3:0] port_array [0:1], port_tail);\n",
        "  function integer id(input integer v); id = v; endfunction\n",
        "  logic [W-1:0] bus;\n",
        "  logic [7:0] first, var_array [0:1];\n",
        "  wire [W-1:0] net_array [2], next_net;\n",
        "  wire scalar;\n",
        "  if (1) begin : gen\n",
        "    localparam DEPTH = 2;\n",
        "    logic [W-1:0] nested [0:DEPTH-1];\n",
        "    if (1) begin : inner\n",
        "      localparam W = 3, DEPTH = 4;\n",
        "      localparam BUS = id($bits(bus)), NESTED = id($bits(nested));\n",
        "      localparam VAR_ARRAY = id($bits(var_array)), NET_ARRAY = id($bits(net_array));\n",
        "      localparam FIRST = id($bits(first)), NEXT_NET = id($bits(next_net));\n",
        "      localparam SCALAR = id($bits(scalar));\n",
        "      localparam PORT_A = id($bits(port_a)), PORT_B = id($bits(port_b));\n",
        "      localparam SCALAR_PORT = id($bits(scalar_port));\n",
        "      localparam PORT_ARRAY = id($bits(port_array)), PORT_TAIL = id($bits(port_tail));\n",
        "      wire [id($bits(bus))-1:0] sized;\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
        "module top;\n",
        "  leaf a();\n",
        "  leaf #(5) b();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    for (instance, width) in [("a", 8), ("b", 5)] {
        let scope = format!("top.{instance}.gen.inner");
        for (name, bits) in [
            ("BUS", width),
            ("NESTED", 2 * width),
            ("VAR_ARRAY", 16),
            ("NET_ARRAY", 2 * width),
            ("FIRST", 8),
            ("NEXT_NET", width),
            ("SCALAR", 1),
            ("PORT_A", width),
            ("PORT_B", width),
            ("SCALAR_PORT", 1),
            ("PORT_ARRAY", 8),
            ("PORT_TAIL", 4),
        ] {
            let param = object(&found, &format!("{scope}.{name}"));
            assert!(
                matches!(
                    &found.design.object(param).kind,
                    ObjKind::Param { value: Some(value), .. } if value == &Const::int(bits, 32, true)
                ),
                "{scope}.{name}: {}",
                found.render()
            );
        }
        let sized = object(&found, &format!("{scope}.sized"));
        assert_eq!(
            found.design.r#type(found.design.object(sized).ty).width(),
            Some(width)
        );
    }
}

#[test]
fn constant_functions_use_the_effective_time_scale_of_their_module() {
    let found = systemverilog(concat!(
        "timeunit 1ns/1ps;\n",
        "module fine;\n",
        "  function integer ticks(input integer v); ticks = v + 1us; endfunction\n",
        "  localparam T = ticks(0);\n",
        "endmodule\n",
        "`timescale 1us/1ns\n",
        "module coarse;\n",
        "  function integer ticks(input integer v); ticks = v + 1us; endfunction\n",
        "  if (1) begin : blk\n",
        "    localparam T = ticks(0);\n",
        "  end\n",
        "endmodule\n",
        "module precise;\n",
        "  timeunit 10ns/1ns;\n",
        "  function integer ticks(input integer v); ticks = v + 1us; endfunction\n",
        "  localparam T = ticks(0);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    for (name, ticks) in [("fine.T", 1000), ("coarse.blk.T", 1), ("precise.T", 100)] {
        assert!(
            matches!(
                &found.design.object(object(&found, name)).kind,
                ObjKind::Param { value: Some(value), .. } if value == &Const::int(ticks, 32, true)
            ),
            "{name}: {}",
            found.render()
        );
    }
}

/// What a constant call, the function or its body gets wrong is reported
/// where it stands, and no parameter takes a value from a call that failed
/// (IEEE 1364-2005 §10.3.5; IEEE 1800 §13.4). A call through a hierarchy is
/// an error of the design (§6.20.2), not an unread construct, so the design
/// is complete and reported with errors.
#[test]
fn an_invalid_constant_function_call_is_reported_where_it_stands() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam a = timed(3);\n",
        "  localparam b = missing(1);\n",
        "  localparam c = timed(1, 2);\n",
        "  localparam d = timed;\n",
        "  localparam e = hier(1);\n",
        "  localparam f = u.timed(1);\n",
        "  localparam g = reads(1);\n",
        "  reg [7:0] r;\n",
        "  function [7:0] reads;\n",
        "    input [7:0] x;\n",
        "    begin reads = r + x; end\n",
        "  endfunction\n",
        "  function [7:0] timed;\n",
        "    input [7:0] x;\n",
        "    begin #1 timed = x; end\n",
        "  endfunction\n",
        "  function [7:0] hier;\n",
        "    input [7:0] x;\n",
        "    begin hier = top.r; end\n",
        "  endfunction\n",
        "  leaf u();\n",
        "endmodule\n",
        "module leaf; endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert!(
        has(
            &errors,
            "top.sv:3:18: `missing` is not a function this scope knows"
        ),
        "{}",
        found.render()
    );
    assert!(
        has(&errors, "top.sv:4:18: `timed` takes at most 1 argument"),
        "{}",
        found.render()
    );
    assert!(
        has(
            &errors,
            "top.sv:5:18: `timed` names a function: call it with parentheses"
        ),
        "{}",
        found.render()
    );
    assert!(
        has(
            &errors,
            "top.sv:16:11: a timing control in a constant function"
        ),
        "{}",
        found.render()
    );
    assert!(
        has(
            &errors,
            "top.sv:20:18: a constant function shall not read a hierarchical name"
        ),
        "{}",
        found.render()
    );
    assert!(
        has(
            &errors,
            "top.sv:7:18: `u.timed` is a hierarchical name: a constant expression reads none \
             (IEEE 1800-2017 §6.20.2, §11.2.1)"
        ),
        "{}",
        found.render()
    );
    assert!(
        has(
            &errors,
            "top.sv:12:19: `r` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums"
        ),
        "{}",
        found.render()
    );
    assert_eq!(errors.len(), 7, "{}", found.render());
    assert!(found.has_errors(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for parameter in ["a", "b", "c", "d", "e", "f", "g"] {
        assert!(
            matches!(
                &found
                    .design
                    .object(object(&found, &format!("top.{parameter}")))
                    .kind,
                ObjKind::Param { value: None, .. }
            ),
            "`{parameter}` takes no value from a call that failed"
        );
    }
}

/// A hierarchical name is no operand of a constant expression: a value
/// parameter takes none (IEEE 1800-2017 §6.20.2), the operands of a constant
/// expression are the ones §11.2.1 lists, and elaboration computes parameter
/// values before it resolves hierarchical names (§23.10.4). Icarus Verilog
/// 13.0 refuses the name in Verilog-2005 text with the same rule. A
/// parameter value, a range bound, a generate condition and item, an
/// instance override, a defparam value and a call through a hierarchy each
/// report the name where it stands. A parameter read by its simple name, an
/// upward simple name from a generate block, and a defparam that names its
/// target through the hierarchy (§23.10.1) are unchanged, and a method call
/// on a constant of the scope, the methods of a string aside, and a name a
/// package qualifies are not taken for a hierarchical name.
#[test]
fn a_hierarchical_name_in_a_constant_expression_is_rejected_where_it_stands() {
    const RULE: &str = "is a hierarchical name: a constant expression reads none \
                        (IEEE 1800-2017 §6.20.2, §11.2.1)";
    // A program without its `@`, the `line:column` where the `@` stood and
    // the dotted name it marked.
    fn unmark(program: &str) -> (String, String, String) {
        let at = program.find('@').unwrap();
        let line = program[..at].matches('\n').count() + 1;
        let column = at - program[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        let rest = &program[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
            .unwrap_or(rest.len());
        (
            program.replace('@', ""),
            format!("{line}:{column}"),
            rest[..end].to_owned(),
        )
    }
    // Verilog-2005 writes a generate construct inside a generate region and
    // declares its genvar before the loop; IEEE 1800 lets a construct stand
    // in the body too.
    for (file, read, region, loop_header) in [
        (
            "top.v",
            plain as fn(&str) -> Elaborated,
            ("  generate\n", "  endgenerate\n"),
            "genvar i; for (i = 0; i < @top.P0; i = i + 1) begin : l wire w; end\n",
        ),
        (
            "top.sv",
            systemverilog,
            ("", ""),
            "for (genvar i = 0; i < @top.P0; i = i + 1) begin : l wire w; end\n",
        ),
    ] {
        let (open, close) = region;
        let module =
            |items: String| format!("module top;\n  parameter P0 = 3;\n{items}endmodule\n");
        // What follows the rule for a program: nothing; the code of a range
        // bound, which every bound takes that cannot be evaluated; the
        // lowering of an instance override's expression after the plan has
        // read it, as for a name that resolves to nothing; or the function
        // a call through a hierarchy left uncalled, an unread declaration.
        #[derive(Clone, Copy)]
        enum After {
            Nothing,
            Range,
            Lowered,
            Uncalled,
        }
        let programs = [
            (After::Nothing, module("  localparam T = $sqrt(1 ? 4 : @top.P0);\n".into())),
            (After::Nothing, module("  localparam T = $sqrt($itor(@top.P0));\n".into())),
            (After::Nothing, module("  localparam T = $sqrt(@top.P0);\n".into())),
            (After::Nothing, module("  localparam T = $itor(@top.P0);\n".into())),
            (After::Nothing, module("  localparam T = 1 ? 4.0 : $sqrt(@top.P0);\n".into())),
            (After::Nothing, module("  localparam T = 0 ? $itor(@top.P0) : 4.0;\n".into())),
            (After::Nothing, module(format!(
                "{open}  if (1) begin : g localparam G = 1; wire w; end\n{close}  localparam T = @g.G;\n"
            ))),
            (After::Nothing, module(format!(
                "{open}  if (1) begin : g localparam U = @top.P0; wire w; end\n{close}"
            ))),
            (After::Range, module("  wire [@top.P0:0] w;\n".to_owned())),
            (After::Nothing, module(format!(
                "{open}  if (@top.P0 > 2) begin : g wire w; end\n{close}"
            ))),
            (After::Nothing, module(format!(
                "{open}  case (P0) @top.P0: begin : g wire w; end default: begin : d wire v; end endcase\n{close}"
            ))),
            (After::Nothing, module(format!("{open}  {loop_header}{close}"))),
            (
                After::Nothing,
                concat!(
                    "module leaf #(parameter W = 8);\n",
                    "endmodule\n",
                    "module top;\n",
                    "  leaf #(.W(4)) u();\n",
                    "  localparam T = @u.W;\n",
                    "endmodule\n",
                )
                .to_owned(),
            ),
            (
                After::Lowered,
                concat!(
                    "module leaf #(parameter W = 8);\n",
                    "endmodule\n",
                    "module top;\n",
                    "  leaf #(.W(4)) u();\n",
                    "  leaf #(.W(@u.W)) u2();\n",
                    "endmodule\n",
                )
                .to_owned(),
            ),
            (
                After::Lowered,
                concat!(
                    "module leaf #(parameter W = 8);\n",
                    "endmodule\n",
                    "module top;\n",
                    "  leaf #(.W(4)) u();\n",
                    "  leaf #(@u.W) u2();\n",
                    "endmodule\n",
                )
                .to_owned(),
            ),
            (
                After::Nothing,
                concat!(
                    "module leaf #(parameter W = 8);\n",
                    "endmodule\n",
                    "module top;\n",
                    "  leaf #(.W(4)) u();\n",
                    "  leaf u2();\n",
                    "  defparam u2.W = @u.W;\n",
                    "endmodule\n",
                )
                .to_owned(),
            ),
            (
                After::Uncalled,
                concat!(
                    "module leaf;\n",
                    "  function integer f(input integer a); f = a + 1; endfunction\n",
                    "endmodule\n",
                    "module top;\n",
                    "  leaf u();\n",
                    "  localparam T = @u.f(1);\n",
                    "endmodule\n",
                )
                .to_owned(),
            ),
            (
                After::Nothing,
                concat!(
                    "module top;\n",
                    "  parameter P0 = 3;\n",
                    "  initial begin : b\n",
                    "    localparam N = @top.P0;\n",
                    "  end\n",
                    "endmodule\n",
                )
                .to_owned(),
            ),
        ];
        for (after, marked) in programs {
            let (program, at, name) = unmark(&marked);
            let found = read(&program);
            let (code, next, unread): (_, Option<String>, Option<Section>) = match after {
                After::Nothing => (Code::Parameter, None, None),
                After::Range => (Code::Range, None, None),
                After::Lowered => (
                    Code::Parameter,
                    Some(format!(
                        "{file}:{at}: a hierarchical reference (IEEE 1364-2005 §12.5; IEEE 1800 \
                         clause 23) is not elaborated yet"
                    )),
                    Some(Section::Names),
                ),
                After::Uncalled => (
                    Code::Parameter,
                    Some(format!(
                        "{file}:2:3: a function declaration (IEEE 1364-2005 clause 10; IEEE 1800 \
                         clause 13) is not elaborated yet"
                    )),
                    Some(Section::TasksFunctions),
                ),
            };
            let mut expected = vec![format!("{file}:{at}: `{name}` {RULE}")];
            expected.extend(next);
            assert_eq!(
                problems(&found, Severity::Error),
                expected,
                "{program}\n{}",
                found.render()
            );
            let Some(diagnostic) = found.diagnostics.first() else {
                panic!("{program}\n{}", found.render())
            };
            assert_eq!(diagnostic.code, code, "{program}");
            assert_eq!(
                found.unsupported().collect::<Vec<_>>(),
                unread.into_iter().collect::<Vec<_>>(),
                "{program}\n{}",
                found.render()
            );
        }
        // The control: the parameters read by their simple names, from the
        // module and from a generate block, and a defparam that names its
        // target through the hierarchy.
        let found = read(&format!(
            concat!(
                "module leaf #(parameter W = 8);\n",
                "endmodule\n",
                "module top;\n",
                "  parameter P0 = 3;\n",
                "  localparam T = P0;\n",
                "{}",
                "  if (1) begin : g localparam U = P0; wire w; end\n",
                "{}",
                "  leaf #(.W(4)) u();\n",
                "  leaf u2();\n",
                "  defparam u2.W = P0 + 1;\n",
                "endmodule\n",
            ),
            open, close
        ));
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{}", found.render());
        for (path, expected) in [("top.T", 3), ("top.g.U", 3), ("top.u2.W", 4)] {
            assert!(
                matches!(
                    &found.design.object(object(&found, path)).kind,
                    ObjKind::Param { value: Some(value), .. }
                        if *value == Const::int(expected, 32, true)
                ),
                "{path}: {}",
                found.render()
            );
        }
    }
    // A method call on a constant of the scope and a member select of one
    // are no hierarchical names either, and neither is a name a package
    // qualifies. The typing evaluator reports each where it stands: the
    // member an unpacked array does not have as an error of the design
    // (IEEE 1800-2017 §6.22.2: a member select names a member of a struct or
    // a union), the name in another scope as not elaborated yet.
    for (program, at, code, what) in [
        (
            concat!(
                "package pkg;\n",
                "  localparam K = 4;\n",
                "endpackage\n",
                "module top;\n",
                "  localparam T = pkg::K;\n",
                "endmodule\n",
            ),
            "top.sv:5:18",
            Code::Unsupported,
            "a name in another scope",
        ),
        (
            concat!(
                "module top;\n",
                "  parameter int A[2] = '{1, 2};\n",
                "  parameter X = A.x;\n",
                "endmodule\n",
            ),
            "top.sv:3:19",
            Code::Parameter,
            "a value of type `int $ [0:1]` has no method `x`",
        ),
    ] {
        let found = systemverilog(program);
        let errors = problems(&found, Severity::Error);
        assert!(
            has(&errors, &format!("{at}: {what}")),
            "{program}\n{}",
            found.render()
        );
        assert!(
            found
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == code && diagnostic.message.starts_with(what)),
            "{program}\n{}",
            found.render()
        );
        assert!(
            !has(&errors, "is a hierarchical name"),
            "{program}\n{}",
            found.render()
        );
    }
    // A method of a string the typing evaluator reads, `atoi` (IEEE 1800-2017
    // §6.16.9), is read where a constant is: the leading digits of `"abc"`
    // are none, so the value is 0, and nothing is reported.
    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter string S = \"abc\";\n",
        "  parameter N = S.atoi();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(top_parameter(&found, "N"), Some(Const::int(0, 32, true)));
}

/// A name in a constant expression is the typing layer's reading of it, in
/// every place elaboration reads one: a parameter value, a range bound, a
/// generate condition, an instance override, a defparam value, a `$display`
/// probe and a constant function's body. A name the scope does not know and
/// a net or a variable (IEEE 1800-2017 §6.20.2: a constant expression reads
/// the parameters, localparams, specparams and genvars of its scope, and the
/// members of enums) are rejected in its words. An instance, a generate
/// block, an event and a genvar outside its loop (§27.4) name something that
/// is no value at all. A system task has none to give (§21.1), and a constant
/// expression takes the value of a constant system function only.
#[test]
fn a_name_in_a_constant_expression_is_read_by_the_typing_layer() {
    const VARIABLE: &str =
        "is a variable: a constant expression may only read parameters, localparams, specparams, \
         genvars and the members of enums";
    const UNKNOWN: &str = "is not a name this scope knows";
    const NO_VALUE: &str = "does not name a parameter or a loop index variable in this scope";
    // The declarations every program of the loop stands in, before `items`.
    const AROUND: &str = "module leaf #(parameter W = 1); endmodule\nmodule top;\n  \
         if (1) begin : g wire w; end\n  leaf u2();\n";
    for (declaration, name, message, in_function) in [
        ("", "missing", format!("`missing` {UNKNOWN}"), true),
        ("wire [7:0] w;", "w", format!("`w` {VARIABLE}"), true),
        ("integer v;", "v", format!("`v` {VARIABLE}"), true),
        ("event e;", "e", format!("`e` {NO_VALUE}"), false),
        ("genvar i;", "i", format!("`i` {NO_VALUE}"), false),
        ("", "g", format!("`g` {NO_VALUE}"), false),
        ("", "u2", format!("`u2` {NO_VALUE}"), false),
    ] {
        let mut places = vec![
            format!("localparam P = {name};"),
            format!("wire [{name}:0] x;"),
            format!("if ({name}) begin : h wire y; end"),
            format!("leaf #(.W({name})) u3();"),
            format!("leaf u4(); defparam u4.W = {name};"),
        ];
        if in_function {
            places.push(format!(
                "function automatic integer f(input integer a); return {name} + a; endfunction\n  \
                 localparam P = f(1);"
            ));
        }
        for items in places {
            let found = systemverilog(&format!("{AROUND}  {declaration}\n  {items}\nendmodule\n"));
            let errors = problems(&found, Severity::Error);
            assert!(
                errors.iter().any(|error| error.contains(&message)),
                "{declaration} `{name}` in `{items}`: `{message}` not in {errors:?}"
            );
        }
        let probe = block_probe(&format!(
            "{AROUND}  {declaration}\n  initial $display(\"%m %0d\", {name});\nendmodule"
        ));
        let error = probe.unwrap_err();
        assert!(error.contains(&message), "{declaration} `{name}`: {error}");
    }
    for name in ["$display", "$time", "$nosuch"] {
        let found = systemverilog(&format!(
            "module top; localparam P = {name}; wire [{name}:0] w; if ({name}) begin : g wire y; end endmodule"
        ));
        let message = format!("`{name}` is not a constant system function");
        let errors = problems(&found, Severity::Error);
        assert_eq!(
            errors
                .iter()
                .filter(|error| error.contains(&message))
                .count(),
            3,
            "{name}: {errors:?}"
        );
        // An error of the design, not a construct elaboration does not read.
        assert!(
            found
                .diagnostics
                .iter()
                .all(|diagnostic| matches!(diagnostic.code, Code::Parameter | Code::Range)),
            "{name}: {}",
            found.render()
        );
    }
}

#[test]
fn string_length_in_a_constant_expression_returns_a_signed_int() {
    let found = systemverilog(
        r#"module top;
             localparam string S = "a\nb", EMPTY = "";
             localparam N = S.len(), BARE = S.len, ZERO = EMPTY.len();
             localparam HI = N[32];
           endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, length) in [("N", 3), ("BARE", 3), ("ZERO", 0)] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(length, 32, true))
        );
    }
    assert_eq!(top_parameter(&found, "HI"), Some(Const::int(0, 1, false)));
}

/// A misused `len` is rejected where it stands: with an argument, with a
/// `with` clause (IEEE 1800-2017 Annex A.8.2), and called on a value that is
/// not a string (§6.16.1), in the words of the typing layer that reads the
/// call: a method call on a value of another type is a construct elaboration
/// does not read yet, so the design stays incomplete.
#[test]
fn string_length_rejects_arguments_and_nonstring_receivers() {
    for (declaration, expression, column, message) in [
        (
            "string S = \"a\"",
            "S.len(1)",
            18,
            "the `len` method of a string takes no arguments, not 1",
        ),
        (
            "string S = \"a\"",
            "S.len() with (1)",
            26,
            "`len` does not accept a `with` clause",
        ),
        ("int I = 4", "I.len()", 18, "a method call on `I`"),
        (
            "PACKED = \"abc\"",
            "PACKED.len()",
            18,
            "a method call on `PACKED`",
        ),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  localparam {declaration};\n  localparam N = {expression};\nendmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert!(
            has(&errors, &format!("top.sv:3:{column}: {message}")),
            "{}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "N"), None);
    }
}

/// A method of a string that is called wrongly is reported by the typing
/// layer that reads it (IEEE 1800-2017 Annex A.8.2, §6.16): without the
/// parentheses its argument needs, with a `with` clause, with another
/// number of arguments, and with a name the string type has no method of.
/// Each is an error of the design, which stays complete. A method called on
/// a value of another type is a construct elaboration does not read yet,
/// and no method call is taken for a hierarchical name.
#[test]
fn string_methods_report_a_misused_call_and_keep_other_methods_unread() {
    for (declaration, expression, column, message) in [
        (
            "string S = \"a\"",
            "S.getc",
            20,
            "`getc` is a method of a string: call it with parentheses and its required arguments",
        ),
        (
            "string S = \"a\"",
            "S.substr",
            20,
            "`substr` is a method of a string: call it with parentheses and its required arguments",
        ),
        (
            "string S = \"a\"",
            "S.getc(1, 2)",
            18,
            "the `getc` method of a string takes 1 argument, not 2",
        ),
        (
            "string S = \"a\"",
            "S.substr(1)",
            18,
            "the `substr` method of a string takes 2 arguments, not 1",
        ),
        (
            "string S = \"a\"",
            "S.compare()",
            18,
            "the `compare` method of a string takes 1 argument, not 0",
        ),
        (
            "string S = \"a\"",
            "S.getc(0) with (1)",
            28,
            "`getc` does not accept a `with` clause",
        ),
        (
            "string S = \"a\"",
            "S.toupper() with (1)",
            30,
            "`toupper` does not accept a `with` clause",
        ),
        (
            "string S = \"abc\"",
            "S.bogus()",
            20,
            "`bogus` is not a method of a value of type `string`",
        ),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  localparam {declaration};\n  localparam N = {expression};\nendmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(
            errors,
            [format!("top.sv:3:{column}: {message}")],
            "{expression}: {}",
            found.render()
        );
        assert!(
            found.design.is_complete(),
            "{expression}: {}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "N"), None, "{expression}");
    }
    for (declaration, expression, what) in [
        ("int I = 4", "I.getc(0)", "a method call on `I`"),
        (
            "PACKED = \"abc\"",
            "PACKED.substr(0, 1)",
            "a method call on `PACKED`",
        ),
        ("string S = \"abc\"", "S[0].len()", "a method call on `S`"),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  localparam {declaration};\n  localparam N = {expression};\nendmodule"
        ));
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{expression}: {}", found.render())
        };
        assert_eq!(diagnostic.code, Code::Unsupported, "{expression}");
        assert_eq!(diagnostic.section, Some(Section::Typing), "{expression}");
        assert!(
            diagnostic.message.ends_with(&format!(
                "{what} (IEEE 1364-2005 §5.4; IEEE 1800 clause 11) is not elaborated yet"
            )),
            "{expression}: {}",
            diagnostic.message
        );
        assert!(
            !found.design.is_complete(),
            "{expression}: {}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "N"), None, "{expression}");
    }
}

/// The methods of a string parameter in a constant expression (IEEE
/// 1800-2017 §6.16.1, §6.16.3 to §6.16.8) are read through the typing
/// evaluator over the elaboration scope, in a parameter initializer as in a
/// constant function. The elaborator's own evaluator reported every method
/// but `len` as a call it does not read, where the typing evaluator and
/// Verilator 5.054 read each (the “String methods” row the measurement of
/// `docs/constant-evaluators.md` held for #511): for `S = "abc"`,
/// `S.getc(0)`, `S.getc(5)` and `S.getc(-1)` read 97, 0 and 0,
/// `S.toupper()` and `S.tolower()` the string in its case,
/// `S.compare("abc")` and `S.icompare("ABC")` 0, and `S.substr(1, 2)`
/// `"bc"`. `getc` gives a signed `byte` (§6.16.3, §6.11.1); the empty string
/// reads 0 from `len` and from `getc`; an index that is negative or past the
/// string reads 0, and a `substr` outside the string the empty string
/// (§6.16.3, §6.16.8). An arm a conditional does not take reads the type of
/// the method and not its value (§11.4.11). A constant function returns no
/// string here, so its functions compare the string a method gives: `upper`
/// and `lower` give 10 when `toupper` and `tolower` turn `aBc` to the case
/// asked for, and `part` 201 when `substr` gives `bc`. A constant function
/// that an argument of a method calls runs, and counts as called: it is not
/// reported as a function no constant expression read.
#[test]
fn string_methods_are_read_in_a_parameter_initializer_and_in_a_constant_function() {
    let found = systemverilog(
        r#"module top;
             localparam string S = "abc", MIXED = "aBc", EMPTY = "";
             localparam G0 = S.getc(0), G2 = S.getc(2), G5 = S.getc(5), GN = S.getc(-1), GE = EMPTY.getc(0);
             localparam string UP = S.toupper(), LOW = S.tolower();
             localparam string WHOLE = S.substr(0, 2), PART = S.substr(1, 2), BACK = S.substr(2, 3);
             localparam string OFF = S.substr(-1, 1), NONE = EMPTY.substr(0, 0);
             localparam SAME = S.compare("abc"), NEXT = S.compare("aab"), FOLD = S.icompare("ABC"), CASE = S.icompare("aab");
             localparam UNTAKEN = 1 ? 5 : S.getc(9);
             function automatic int len(input string s); return s.len(); endfunction
             function automatic int getc(input string s, input int i); return s.getc(i); endfunction
             function automatic int upper(input string s);
               string u;
               u = s.toupper();
               return (u.compare("ABC") == 0) * 10 + (u.compare("aBc") == 0);
             endfunction
             function automatic int lower(input string s);
               string u;
               u = s.tolower();
               return (u.compare("abc") == 0) * 10 + (u.compare("aBc") == 0);
             endfunction
             function automatic int part(input string s, input int i, input int j);
               string u;
               u = s.substr(i, j);
               return u.len() * 100 + (u.compare("bc") == 0);
             endfunction
             function automatic int compare(input string a, input string b); return a.compare(b); endfunction
             function automatic int icompare(input string a, input string b); return a.icompare(b); endfunction
             function automatic int next(input int x); return x + 1; endfunction
             localparam string BY_FUNCTION = S.substr(next(0), next(1));
             localparam FOLDED = S.compare(S.toupper());
             localparam FL = len(S), FE = len(EMPTY), FG2 = getc(S, 2), FGN = getc(S, -1), FGE = getc(EMPTY, 0);
             localparam FUP = upper(MIXED), FLOW = lower(MIXED), FPART = part(S, 1, 2), FNONE = part(EMPTY, 0, 0);
             localparam FSAME = compare(S, "abc"), FNEXT = compare(S, "aab"), FFOLD = icompare(S, "ABC");
           endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let byte = |value| Some(Const::int(value, 8, true));
    let int = |value| Some(Const::int(value, 32, true));
    let text = |value: &str| Some(Const::Str(value.as_bytes().to_vec()));
    for (name, expected) in [
        ("G0", byte(97)),
        ("G2", byte(99)),
        ("G5", byte(0)),
        ("GN", byte(0)),
        ("GE", byte(0)),
        ("FL", int(3)),
        ("FE", int(0)),
        ("FG2", int(99)),
        ("FGN", int(0)),
        ("FGE", int(0)),
        ("SAME", int(0)),
        ("NEXT", int(1)),
        ("FOLD", int(0)),
        ("CASE", int(1)),
        ("FSAME", int(0)),
        ("FNEXT", int(1)),
        ("FFOLD", int(0)),
        ("FUP", int(10)),
        ("FLOW", int(10)),
        ("FPART", int(201)),
        ("FNONE", int(0)),
        ("FOLDED", int(32)),
        ("UP", text("ABC")),
        ("LOW", text("abc")),
        ("WHOLE", text("abc")),
        ("PART", text("bc")),
        ("BACK", text("")),
        ("OFF", text("")),
        ("NONE", text("")),
        ("BY_FUNCTION", text("bc")),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            expected,
            "{name}: {}",
            found.render()
        );
    }
    // The arm not taken gives the signed `byte` of `getc` to the type of the
    // conditional, as a call of a constant function does, and no value.
    assert_eq!(
        top_parameter(&found, "UNTAKEN"),
        Some(Const::int(5, 32, true)),
        "{}",
        found.render()
    );
}

/// The methods of a string are read wherever a constant expression stands:
/// in a range bound, in a generate condition and in an instance override.
#[test]
fn string_methods_are_read_in_a_range_bound_a_generate_condition_and_an_instance_override() {
    let found = systemverilog(concat!(
        "module leaf #(parameter string S = \"abc\", parameter N = S.len(), parameter M = S.compare(\"ab\"));\n",
        "  wire [S.getc(0) - 97:0] narrow;\n",
        "endmodule\n",
        "module top;\n",
        "  localparam string S = \"abc\";\n",
        "  wire [S.len():0] wide;\n",
        "  if (S.compare(\"abc\") == 0) begin : taken\n",
        "    localparam string T = S.toupper();\n",
        "  end\n",
        "  leaf #(.S(\"hello\")) u();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (path, width) in [("top.wide", 4), ("top.u.narrow", 8)] {
        let net = found.design.object(object(&found, path));
        assert_eq!(found.design.r#type(net.ty).width(), Some(width), "{path}");
    }
    for (path, value) in [("top.u.N", 5), ("top.u.M", 7)] {
        assert!(
            matches!(
                &found.design.object(object(&found, path)).kind,
                ObjKind::Param { value: Some(v), .. } if *v == Const::int(value, 32, true)
            ),
            "{path}: {}",
            found.render()
        );
    }
    assert_eq!(
        top_parameter(&found, "taken.T"),
        Some(Const::Str(b"ABC".to_vec())),
        "{}",
        found.render()
    );
}

/// A `$display` probe reads the methods of a string parameter through the
/// typing evaluator, as it reads the parameter itself.
#[test]
fn a_display_probe_reads_the_methods_of_a_string_parameter() {
    let program = concat!(
        "module top;\n",
        "  localparam string S = \"abc\";\n",
        "  initial $display(\"%m %0d %0d\", S.len(), S.getc(1));\n",
        "endmodule\n",
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    assert_eq!(
        iapyx::elab::probe::lines(files, Some("top")).unwrap(),
        ["top 3 98"]
    );
}

/// A known conditional types a string method and a string index in either arm
/// (IEEE 1800-2017 §11.4.11). Only the selected arm needs the index's value.
/// A constant function referenced by the skipped arm is still checked.
#[test]
fn a_conditional_only_needs_a_string_index_value_in_the_selected_arm() {
    let program = |declaration: &str, condition: u8, operand: &str| {
        systemverilog(&format!(
            "module top;
               localparam string S = \"abc\";
               {declaration}
               localparam N = {condition} ? 42 : {operand};
             endmodule"
        ))
    };
    for (declaration, operand) in [
        ("int signal;", "S.getc(signal)"),
        ("int signal;", "S[signal]"),
        (
            "function automatic int idx(); return 1; endfunction",
            "S.getc(idx())",
        ),
        (
            "function automatic int idx(); return 1; endfunction",
            "S[idx()]",
        ),
    ] {
        let found = program(declaration, 1, operand);
        assert!(
            found.diagnostics.is_empty(),
            "{operand}: {}",
            found.render()
        );
        assert_eq!(
            top_parameter(&found, "N"),
            Some(Const::int(42, 32, true)),
            "{operand}"
        );
    }
    for operand in ["S.getc(signal)", "S[signal]"] {
        let found = program("int signal;", 0, operand);
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| error.contains("`signal` is a variable")),
            "{operand}: {}",
            found.render()
        );
    }
    let found = program("", 1, "S.getc()");
    assert!(
        problems(&found, Severity::Error)
            .iter()
            .any(|error| error.contains("takes 1 argument")),
        "{}",
        found.render()
    );
}

/// A hierarchical name the typing evaluator reaches is reported where it
/// stands, with the words the elaborator gives the same name in an operand
/// (IEEE 1800-2017 §6.20.2, §11.2.1): in an argument of a constant function,
/// in a concatenation, in a method of a string and in a select of a named
/// constant, in a taken arm and in an untaken one. The receiver is read
/// downward through a module instance,
/// upward through the top and into a generate block, and it is no variable:
/// the evaluator's `error` placeholder is never named as the receiver of a
/// member select. A call through a hierarchy is the same rule. What the
/// receiver names decides: a method of a string, a member of a constant and
/// a variable are read as themselves, and a name a package qualifies is no
/// hierarchical name.
#[test]
fn a_hierarchical_name_the_typing_evaluator_reaches_is_reported_as_one() {
    const RULE: &str = "is a hierarchical name: a constant expression reads none \
                        (IEEE 1800-2017 §6.20.2, §11.2.1)";
    let source = concat!(
        "module leaf; parameter P = 1; endmodule\n",
        "module top;\n",
        "  leaf u();\n",
        "  if (1) begin : g localparam G = 2; wire w; end\n",
        "  localparam string S = \"abc\";\n",
        "  localparam OK = 5;\n",
        "  int v;\n",
        "  function automatic int f(input int a); return a; endfunction\n",
        "  localparam VALID = f(0);\n",
        "  localparam N = EXPR;\n",
        "endmodule\n",
    );
    // The `line:column` of `needle` in the program, and its line alone.
    let position = |program: &str, needle: &str| {
        let at = program.find(needle).unwrap();
        let line = program[..at].matches('\n').count() + 1;
        let column = at - program[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        (line, column)
    };
    let at = |program: &str, needle: &str| {
        let (line, column) = position(program, needle);
        format!("top.sv:{line}:{column}")
    };
    let on_line = |program: &str, needle: &str| {
        let (line, _) = position(program, needle);
        format!("top.sv:{line}:")
    };
    for name in ["u.P", "top.P", "g.G"] {
        for construct in [
            format!("{{{name}}}"),
            format!("f({name})"),
            format!("S.getc({name})"),
            format!("{{S.getc({name})}}"),
            format!("OK[{name}]"),
            format!("OK[{name}:0]"),
            format!("OK[{name}+:2]"),
        ] {
            for expression in [
                construct.clone(),
                format!("1 ? {construct} : 42"),
                format!("1 ? 42 : {construct}"),
            ] {
                let program = source.replace("EXPR", &expression);
                let found = systemverilog(&program);
                let errors = problems(&found, Severity::Error);
                assert_eq!(
                    errors,
                    [format!("{}: `{name}` {RULE}", at(&program, name))],
                    "{expression}\n{}",
                    found.render()
                );
                let Some(diagnostic) = found.diagnostics.first() else {
                    panic!("{expression}\n{}", found.render())
                };
                // An error of the design at the name, which stays without
                // a value: no construct is left unread.
                assert_eq!(diagnostic.code, Code::Parameter, "{expression}");
                assert!(
                    found.unsupported().next().is_none(),
                    "{expression}\n{}",
                    found.render()
                );
                assert_eq!(top_parameter(&found, "N"), None, "{expression}");
            }
        }
    }
    // A call through a hierarchy is the same rule, for a callee the scope
    // knows and for one it does not.
    for (call, callee) in [
        ("u.f(1)", "u.f"),
        ("top.f(1)", "top.f"),
        ("g.f(1)", "g.f"),
        ("u.S.len()", "u.S.len"),
    ] {
        for expression in [
            call.to_owned(),
            format!("{{{call}}}"),
            format!("f({call})"),
            format!("1 ? 42 : f({call})"),
            format!("S.getc({call})"),
        ] {
            let program = source.replace("EXPR", &expression);
            let found = systemverilog(&program);
            let errors = problems(&found, Severity::Error);
            assert_eq!(
                errors,
                [format!("{}: `{callee}` {RULE}", at(&program, callee))],
                "{expression}\n{}",
                found.render()
            );
            let Some(diagnostic) = found.diagnostics.first() else {
                panic!("{expression}\n{}", found.render())
            };
            assert_eq!(diagnostic.code, Code::Parameter, "{expression}");
            assert!(
                found.unsupported().next().is_none(),
                "{expression}\n{}",
                found.render()
            );
        }
    }
    // The controls: what the receiver names decides.
    for (expression, message) in [
        ("S.getc(OK)", None),
        ("1 ? 42 : S.getc(OK)", None),
        ("{S.getc(OK)}", None),
        ("f(S.getc(OK))", None),
        ("1 ? 42 : f(S.getc(OK))", None),
        ("f(OK.x)", Some("`logic signed [31:0]` has no member `x`")),
        (
            "1 ? 42 : f(OK.x)",
            Some("`logic signed [31:0]` has no member `x`"),
        ),
        ("f(v.x)", Some("`v` is a variable")),
        ("1 ? 42 : f(v.x)", Some("`int` has no member `x`")),
        ("{v.x}", Some("`v` is a variable")),
        ("f(v[0])", Some("`v` is a variable")),
    ] {
        let program = source.replace("EXPR", expression);
        let found = systemverilog(&program);
        let errors = problems(&found, Severity::Error);
        let line = on_line(&program, expression);
        let reported = errors
            .iter()
            .filter(|error| error.starts_with(&line))
            .cloned()
            .collect::<Vec<_>>();
        match message {
            None => assert!(reported.is_empty(), "{expression}: {reported:?}"),
            Some(message) => {
                assert_eq!(reported.len(), 1, "{expression}: {reported:?}");
                assert!(reported[0].contains(message), "{expression}: {reported:?}");
            }
        }
        assert!(
            !errors.iter().any(|error| error.contains("`error`")),
            "{expression}: {errors:?}"
        );
    }
    // The untaken call needs only the type of v[0] (IEEE 1800-2017 §11.4.11).
    let found = systemverilog(&source.replace("EXPR", "1 ? 42 : f(v[0])"));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "N"), Some(Const::int(42, 32, true)));

    // A name a package qualifies stays a construct not read yet, in the
    // words of neither rule.
    let packaged = format!("package pkg; localparam K = 4; endpackage\n{source}");
    for expression in ["{pkg::K}", "f(pkg::K)", "1 ? 42 : f(pkg::K)"] {
        let found = systemverilog(&packaged.replace("EXPR", expression));
        let errors = problems(&found, Severity::Error);
        assert!(
            has(&errors, "not elaborated yet"),
            "{expression}: {errors:?}"
        );
        assert!(
            !errors
                .iter()
                .any(|error| error.contains("hierarchical") || error.contains("`error`")),
            "{expression}: {errors:?}"
        );
    }
}

/// A `$display` probe reads the arguments of a method of a string where the
/// call stands: a parameter of the block around it hides the module's
/// (IEEE 1364-2005 §12.2.1), and a specparam is read as a process reads it
/// (IEEE 1800-2017 §6.20.5), as an index of the string reads them.
#[test]
fn a_display_probe_reads_a_method_argument_where_the_call_stands() {
    for read in ["S.getc(I)", "S[I]"] {
        let block = format!(
            concat!(
                "module top;\n",
                "  parameter string S = \"abc\";\n",
                "  parameter I = 0;\n",
                "  initial begin : b\n",
                "    localparam I = 1;\n",
                "    $display(\"%m %0d\", {});\n",
                "  end\n",
                "endmodule\n",
            ),
            read
        );
        assert_eq!(block_probe(&block).unwrap(), ["top.b 98"], "{read}");
        let specparam = format!(
            concat!(
                "module top;\n",
                "  localparam string S = \"abc\";\n",
                "  specparam I = 1;\n",
                "  initial $display(\"%m %0d\", {});\n",
                "endmodule\n",
            ),
            read
        );
        assert_eq!(block_probe(&specparam).unwrap(), ["top 98"], "{read}");
    }
}

/// A function no constant expression called is reported as unread, and one
/// a constant expression called is not: its body was read as it ran.
#[test]
fn a_function_is_read_where_a_constant_expression_calls_it() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam a = used(from_argument(1));\n",
        "  function int used(input int v);\n",
        "    return inc(inc(v));\n",
        "  endfunction\n",
        "  function int inc(input int v);\n",
        "    return v + 1;\n",
        "  endfunction\n",
        "  function int from_argument(input int v);\n",
        "    return v + 1;\n",
        "  endfunction\n",
        "  function int unused(input int v);\n",
        "    return v - 1;\n",
        "  endfunction\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [format!(
            "top.sv:12:3: a function declaration ({}) is not elaborated yet",
            Section::TasksFunctions.citation()
        )],
        "{}",
        found.render()
    );
    assert_eq!(
        found.unsupported().collect::<Vec<_>>(),
        [Section::TasksFunctions]
    );
    assert!(matches!(
        &found.design.object(object(&found, "top.a")).kind,
        ObjKind::Param { value: Some(value), .. } if value == &Const::int(4, 32, true)
    ));
}

#[test]
fn an_attribute_instance_does_not_rename_the_declaration_it_precedes() {
    let read = |language: Language, text: &str| {
        let unit = SourceUnit::file("top.v", Arc::from(text));
        elaborate(
            vec![SourceFile::with_source(language.parse(text), unit)],
            None,
        )
    };
    let module = concat!(
        "{} module leaf(input a, output y);\n",
        "  assign y = ~a;\n",
        "endmodule\n",
        "module top;\n",
        "  wire a, y;\n",
        "  leaf u(a, y);\n",
        "endmodule\n",
    );
    let primitive = concat!(
        "{} primitive leaf(output y, input a);\n",
        "  table\n",
        "    0 : 0 ;\n",
        "    1 : 1 ;\n",
        "  endtable\n",
        "endprimitive\n",
        "module top;\n",
        "  wire a, y;\n",
        "  leaf u(y, a);\n",
        "endmodule\n",
    );
    let interface = concat!(
        "{} interface leaf(input logic a);\n",
        "  logic y;\n",
        "  assign y = ~a;\n",
        "endinterface\n",
        "module top;\n",
        "  logic a;\n",
        "  leaf u(a);\n",
        "endmodule\n",
    );
    let program = concat!(
        "{} program leaf(input a);\n",
        "  initial $display(\"%m\");\n",
        "endprogram\n",
        "module top;\n",
        "  wire a;\n",
        "  leaf u(a);\n",
        "endmodule\n",
    );
    let both = [Language::Verilog2005, Language::SystemVerilog];
    let reports = |found: &Elaborated| {
        found
            .diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.code,
                    diagnostic.section,
                    diagnostic.message.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    for (text, kind, languages) in [
        (module, DefKind::Module, &both[..]),
        (primitive, DefKind::Udp, &both[..]),
        (interface, DefKind::Interface, &both[1..]),
        (program, DefKind::Program, &both[1..]),
    ] {
        for &language in languages {
            let attributed = read(language, &text.replace("{}", "(* keep *) "));
            let design = &attributed.design;
            let definition = design.def(design.instance(instance(&attributed, "top.u")).def);
            assert_eq!(
                (definition.name.as_str(), definition.kind),
                ("leaf", kind),
                "{kind:?} in {language:?}:\n{}",
                attributed.render()
            );
            let bare = read(language, &text.replace("{}", ""));
            assert_eq!(
                reports(&attributed),
                reports(&bare),
                "{kind:?} in {language:?}"
            );
        }
    }
    for language in both {
        let found = read(
            language,
            &module.replace("{}", "(* keep *) (* full_case *) "),
        );
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        assert_eq!(names(&found, "top.u"), ["a", "y"]);
    }
}

/// A reader of text, in either language.
type Reader = fn(&str) -> Elaborated;

/// The text of each statement of an instance's first process: those of its
/// block, or the statement that is the process on its own.
fn statements(found: &Elaborated, path: &str) -> Vec<String> {
    let (_, body) = procedural(found, path, 0);
    let stmts: Vec<StmtId> = match &stmt(found, body).kind {
        StmtKind::Block { stmts, .. } => stmts.to_vec(),
        _ => vec![body],
    };
    stmts.iter().map(|id| found.design.stmt_text(*id)).collect()
}

#[test]
fn an_attribute_instance_after_an_operator_is_dropped_and_its_operand_kept() {
    // `b + (* k *) c`, `! (* k *) b` and `b ? (* k *) c : d`: the three
    // positions `expression` admits an attribute instance in. Both
    // references read all three. The design is the one the same text
    // without the instances elaborates to.
    let attributed = concat!(
        "module top;\n",
        "  reg b, c, d;\n",
        "  reg [3:0] r;\n",
        "  initial begin\n",
        "    r = b + (* k *) c;\n",
        "    r = ! (* k *) b;\n",
        "    r = b ? (* k *) c : d;\n",
        "  end\n",
        "endmodule\n",
    );
    let bare = attributed.replace("(* k *) ", "");
    for read in [plain, systemverilog] {
        let found = read(attributed);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let (_, body) = procedural(&found, "top", 0);
        let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
            panic!("an initial block");
        };
        let sides: Vec<(ExprId, ExprId)> = stmts
            .iter()
            .filter_map(|id| match &stmt(&found, *id).kind {
                StmtKind::Assign { lhs, rhs, .. } => Some((*lhs, *rhs)),
                _ => None,
            })
            .collect();
        assert_eq!(sides.len(), 3);
        let Binary { op, lhs, rhs } = &expr(&found, sides[0].1).kind else {
            panic!("a sum");
        };
        assert_eq!(*op, BinaryOp::Add);
        assert_eq!([refers(&found, *lhs), refers(&found, *rhs)], ["b", "c"]);
        let Unary { op, operand } = &expr(&found, sides[1].1).kind else {
            panic!("a negation");
        };
        assert_eq!(*op, UnaryOp::LogicalNot);
        assert_eq!(refers(&found, *operand), "b");
        let Conditional {
            cond,
            then,
            otherwise,
        } = &expr(&found, sides[2].1).kind
        else {
            panic!("a conditional");
        };
        assert_eq!(
            [
                refers(&found, *cond),
                refers(&found, *then),
                refers(&found, *otherwise)
            ],
            ["b", "c", "d"]
        );
        assert_eq!(
            statements(&found, "top"),
            ["r = b + c;", "r = !b;", "r = b ? c : d;"]
        );
        assert_eq!(statements(&found, "top"), statements(&read(&bare), "top"));
    }
}

#[test]
fn an_attribute_instance_after_an_operator_is_dropped_in_a_constant_expression() {
    // The same three positions in a parameter's value: both references
    // evaluate them to 3, 1 and 3.
    let attributed = concat!(
        "module top;\n",
        "  localparam [3:0] A = 1 + (* k *) 2;\n",
        "  localparam [3:0] B = !(* k *) 1'b0;\n",
        "  localparam [3:0] C = 1'b1 ? (* k *) 4'd3 : 4'd5;\n",
        "endmodule\n",
    );
    let bare = attributed.replace("(* k *) ", "");
    let values = |found: &Elaborated| -> Vec<u128> {
        ["A", "B", "C"]
            .map(|name| {
                match &found
                    .design
                    .object(object(found, &format!("top.{name}")))
                    .kind
                {
                    ObjKind::Param {
                        value: Some(Const::Int { value, .. }),
                        ..
                    } => value.to_u128().unwrap(),
                    kind => panic!("{kind:?}"),
                }
            })
            .into()
    };
    for read in [plain, systemverilog] {
        let found = read(attributed);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        assert_eq!(values(&found), [3, 1, 3]);
        assert_eq!(values(&found), values(&read(&bare)));
    }
}

#[test]
fn an_attribute_instance_before_the_arguments_of_a_call_is_dropped() {
    // `f (* k *) (b)`: the instance stands between the name and the
    // argument list. A function call is reported as not elaborated yet
    // under its own section, and the instance adds nothing to that report.
    let call = |attribute: &str| {
        format!(
            "module top;\n  reg b;\n  reg [3:0] r;\n  initial r = f {attribute}(b);\n  function [3:0] f(input a); f = a; endfunction\nendmodule\n"
        )
    };
    let report = |found: &Elaborated| {
        found
            .diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.code,
                    diagnostic.section,
                    diagnostic.message.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    for read in [plain, systemverilog] {
        let attributed = read(&call("(* k *) "));
        let bare = read(&call(""));
        assert_eq!(report(&attributed), report(&bare));
        assert!(
            attributed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.section == Some(Section::TasksFunctions)),
            "{}",
            attributed.render()
        );
    }
}

#[test]
fn an_attribute_instance_before_an_operand_is_a_syntax_error_that_keeps_the_operand() {
    // `concatenation` takes an `expression`, which admits an attribute
    // instance only after an operator. Icarus Verilog 13.0 rejects each
    // form and Verilator 5.054 accepts them. The instance is reported once
    // where it stands, and every operand survives it.
    const MESSAGE: &str = "an attribute instance may stand before an operand only after a unary operator, a binary operator or the `?` of a conditional";
    for (form, kept) in [
        (
            "module top;\n  reg b, c;\n  reg [3:0] r;\n  initial r = {(* k *) b, c};\nendmodule\n",
            "r = {b, c};",
        ),
        (
            "module top;\n  reg b, c;\n  reg [3:0] r;\n  initial r = {(* k *) -b, c};\nendmodule\n",
            "r = {-b, c};",
        ),
        (
            "module top;\n  reg b;\n  reg [3:0] r;\n  initial r = {2{(* k *) b}};\nendmodule\n",
            "r = {2{b}};",
        ),
        (
            "module top;\n  reg b;\n  reg [3:0] r;\n  initial r = (* k *) b;\nendmodule\n",
            "r = b;",
        ),
    ] {
        let at = form.find("(* k *)").unwrap();
        let line = form[..at].matches('\n').count() + 1;
        let column = form[..at].rsplit('\n').next().unwrap().chars().count() + 1;
        let readers: [(Reader, &str); 2] = [(plain, "top.v"), (systemverilog, "top.sv")];
        for (read, file) in readers {
            let found = read(form);
            assert_eq!(
                problems(&found, Severity::Error),
                [format!("{file}:{line}:{column}: {MESSAGE}")],
                "{file}:\n{}",
                found.render()
            );
            assert!(found.design.is_complete(), "{file}");
            assert_eq!(statements(&found, "top"), [kept], "{file}");
        }
    }
}

#[test]
fn an_attribute_instance_keeps_a_macromodule_a_macromodule() {
    let text = concat!(
        "{} {keyword} leaf;\n",
        "endmodule\n",
        "module top;\n",
        "  leaf u();\n",
        "endmodule\n",
    );
    let read = |language: Language, text: &str| {
        let unit = SourceUnit::file("top.v", Arc::from(text));
        elaborate(
            vec![SourceFile::with_source(language.parse(text), unit)],
            None,
        )
    };
    let assert_leaf = |found: &Elaborated, kind: DefKind, context: &str| {
        let design = &found.design;
        let definition = design.def(design.instance(instance(found, "top.u")).def);
        assert_eq!(
            (definition.name.as_str(), definition.kind),
            ("leaf", kind),
            "{context}:\n{}",
            found.render()
        );
    };
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        for (keyword, kind) in [
            ("module", DefKind::Module),
            ("macromodule", DefKind::Macromodule),
        ] {
            let context = format!("{keyword} in {language:?}");
            let text = text.replace("{keyword}", keyword);
            let attributed = read(language, &text.replace("{}", "(* keep *) "));
            let bare = read(language, &text.replace("{}", ""));
            assert_leaf(&attributed, kind, &context);
            assert_leaf(&bare, kind, &context);
            assert_eq!(lines(&attributed), lines(&bare), "{context}");
        }
    }
}

#[test]
fn an_attributed_configuration_is_still_reported_where_it_stands() {
    let text = "(* keep *) config cfg;\n  design work.top;\nendconfig\nmodule top; endmodule\n";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let unit = SourceUnit::file("top.v", Arc::from(text));
        let found = elaborate(
            vec![SourceFile::with_source(language.parse(text), unit)],
            None,
        );
        assert_eq!(
            lines(&found),
            ["top.v:1:1: error: a configuration (IEEE 1364-2005 Annex A.1.5; IEEE 1800 Annex A.1.5) is not elaborated yet".to_owned()],
            "{language:?}"
        );
        assert_eq!(found.design.roots(), [instance(&found, "top")]);
    }
}

// ---- a declaration that lists several ports ---------------------------------

#[test]
fn a_port_that_inherits_a_direction_inherits_the_whole_declaration() {
    // The two languages give the second name of `input a, b` a different
    // node; both read as ports of the same declaration.
    let verilog = plain("module m(input a, b, output reg [3:0] c, d, output e);\nendmodule\n");
    let sv = systemverilog(
        "module m(input a, b, output logic [3:0] c, d, output var e);
endmodule
",
    );
    for (found, last) in [(&verilog, false), (&sv, true)] {
        assert!(!found.has_errors(), "{}", found.render());
        let design = &found.design;
        let shape = |path: &str| {
            let port = design.object(object(found, path));
            (
                matches!(port.kind, ObjKind::Var),
                design.r#type(port.ty).width(),
                port.port,
            )
        };
        for path in ["m.a", "m.b"] {
            assert_eq!(
                shape(path),
                (false, Some(1), Some(Direction::Input)),
                "{path}"
            );
        }
        for path in ["m.c", "m.d"] {
            assert_eq!(
                shape(path),
                (true, Some(4), Some(Direction::Output)),
                "{path}"
            );
        }
        assert_eq!(shape("m.e"), (last, Some(1), Some(Direction::Output)));
    }
}

#[test]
fn empty_non_ansi_header_slots_preserve_the_elaborated_wiring() {
    let source = concat!(
        "module leaf(,p,,q,); input p,q; endmodule\n",
        "module top; wire a,b; leaf u(,a); leaf v(,b,,a,); endmodule\n",
    );
    for found in [plain(source), systemverilog(source)] {
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        for (path, p, q) in [("top.u", "a", None), ("top.v", "b", Some("a"))] {
            let child = found.design.instance(instance(&found, path));
            let ports = &found.design.def(child.def).ports;
            let expected = [("", None), ("p", Some(p)), ("", None), ("q", q), ("", None)];
            assert_eq!(child.connections.len(), expected.len());
            for (connection, (formal, actual)) in child.connections.iter().zip(expected) {
                let port = &ports[connection.port.unwrap() as usize];
                assert_eq!(port.name, formal);
                assert!(port.objects().eq((!formal.is_empty()).then_some(formal)));
                assert_eq!(
                    connection.expr.map(|id| refers(&found, id)).as_deref(),
                    actual
                );
            }
        }
    }
}

/// An ANSI-style header may write a port as `direction .name(expr)`, which
/// names the port apart from the object it binds (IEEE 1800 §23.2.2.1/2).
/// Elaboration reads no such binding, so the port is reported at its
/// declaration and the design is incomplete. The port keeps its name and its
/// direction in the port list of its definition, so an instance connects it
/// by order and by name without another report, a connection by the name of
/// the object is refused, and a port after it inherits the direction of its
/// declaration. Both references refuse the form:
/// `tests/elaboration_differential.rs::an_ansi_port_named_apart_from_its_object_is_refused_as_the_references_refuse_it`.
#[test]
fn an_ansi_port_named_apart_from_its_object_is_reported_at_its_declaration() {
    let message = |direction: &str| {
        format!(
            "the ANSI-style port `{direction} .EXT( ... )` with a name apart from its \
             object (IEEE 1364-2005 §12.3; IEEE 1800 clause 23) is not elaborated yet"
        )
    };
    let report = |direction: &str| format!("top.sv:1:13: error: {}", message(direction));
    let ports = |found: &Elaborated, path: &str| -> Vec<(String, Option<Direction>)> {
        let def = found.design.instance(instance(found, path)).def;
        found
            .design
            .def(def)
            .ports
            .iter()
            .map(|port| (port.name.clone(), port.direction))
            .collect()
    };
    for (direction, expected) in [
        ("input", Direction::Input),
        ("output", Direction::Output),
        ("inout", Direction::Inout),
        ("ref", Direction::Ref),
    ] {
        let found = systemverilog(&format!("module leaf({direction} .EXT(sig));\nendmodule\n"));
        assert_eq!(lines(&found), [report(direction)], "{direction}");
        assert!(!found.design.is_complete(), "{direction}");
        assert_eq!(ports(&found, "leaf"), [("EXT".to_owned(), Some(expected))]);
        let def = found.design.instance(instance(&found, "leaf")).def;
        assert!(found.design.def(def).ports[0].object_name().is_empty());
        assert!(found.design.find("leaf.EXT").is_none());
    }
    let found = systemverilog(concat!(
        "module leaf(input .EXT(sig), b); wire sig;\n",
        "  initial $display(\"%b\", EXT); endmodule\n",
        "module top; wire w, x; leaf u(w, x); leaf v(.EXT(w), .b(x)); leaf w(.sig(w));\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 3, "{}", found.render());
    assert!(
        has(&errors, "top.sv:2:26: nothing declares `EXT`"),
        "{errors:?}"
    );
    assert!(
        has(&errors, &format!("top.sv:1:13: {}", message("input"))),
        "{errors:?}"
    );
    assert!(
        has(&errors, "the module `leaf` has no port `sig`"),
        "{errors:?}"
    );
    assert!(!found.design.is_complete(), "{}", found.render());
    assert_eq!(
        ports(&found, "top.u"),
        [
            ("EXT".to_owned(), Some(Direction::Input)),
            ("b".to_owned(), Some(Direction::Input))
        ]
    );
    for path in ["top.u", "top.v"] {
        assert!(found.design.find(&format!("{path}.EXT")).is_none());
        let connected: Vec<String> = found
            .design
            .instance(instance(&found, path))
            .connections
            .iter()
            .map(|connection| refers(&found, connection.expr.unwrap()))
            .collect();
        assert_eq!(connected, ["w", "x"], "{path}");
    }
}

#[test]
fn an_ansi_port_named_apart_from_its_object_keeps_its_header_direction() {
    let found = systemverilog("module leaf(input .EXT(sig)); output EXT; endmodule");
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 2, "{}", found.render());
    assert!(
        has(&errors, "the ANSI-style port `input .EXT"),
        "{errors:?}"
    );
    assert!(
        has(&errors, "`EXT` is not in the port list of the module"),
        "{errors:?}"
    );
    let def = found.design.instance(instance(&found, "leaf")).def;
    assert_eq!(
        found.design.def(def).ports[0].direction,
        Some(Direction::Input)
    );
    assert!(found.design.find("leaf.EXT").is_none());
}

#[test]
fn an_explicit_ansi_ref_port_leaves_a_same_named_body_variable_independent() {
    let found = systemverilog(concat!(
        "module leaf(ref .EXT(sig), ref logic p);\n",
        "  logic sig; logic [7:0] EXT; endmodule\n",
        "module top; logic [7:0] w; logic x;\n",
        "  leaf u(w, x); leaf v(.EXT(), .p(x)); endmodule\n",
    ));
    assert_eq!(found.diagnostics.len(), 1, "{}", found.render());
    assert!(
        found.render().contains("the ANSI-style port `ref .EXT"),
        "{}",
        found.render()
    );
    for path in ["top.u", "top.v"] {
        let ext = object(&found, &format!("{path}.EXT"));
        let local = found.design.object(ext);
        assert_eq!(local.kind, ObjKind::Var);
        assert_eq!(local.port, None);
        assert_eq!(found.design.r#type(local.ty).width(), Some(8));
        assert_eq!(found.design.position(local.loc).unwrap().line, 2);
        assert_eq!(found.design.variable_storage(ext), Some(ext));
        assert_eq!(
            found
                .design
                .variable_storage(object(&found, &format!("{path}.p"))),
            Some(object(&found, "top.x"))
        );
    }
}

#[test]
fn an_explicit_ansi_port_resets_the_type_of_the_next_bare_port() {
    let found = systemverilog(concat!(
        "module leaf(output reg [7:0] a, input .EXT(sig), b);\n",
        "  wire sig; endmodule\n",
    ));
    let b = found.design.object(object(&found, "leaf.b"));
    assert_eq!(b.kind, ObjKind::Net(NetType::Wire));
    assert_eq!(b.port, Some(Direction::Input));
    assert_eq!(found.design.r#type(b.ty).width(), Some(1));
}

#[test]
fn empty_connections_and_multiplication_keep_their_port_slots() {
    let found = systemverilog(concat!(
        "module child(input a, b, c); endmodule\n",
        "module top; wire x, y, z, a, b, c;\n",
        "  child ordered(x, , z); child named(.a(x*y), .b(), .*); endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let connections = |path| &found.design.instance(instance(&found, path)).connections;
    let ordered = connections("top.ordered");
    assert_eq!(ordered.len(), 3);
    assert_eq!(refers(&found, ordered[0].expr.unwrap()), "x");
    assert_eq!(ordered[1].expr, None);
    assert_eq!(refers(&found, ordered[2].expr.unwrap()), "z");
    let named = connections("top.named");
    let Binary {
        op: BinaryOp::Mul,
        lhs,
        rhs,
    } = expr(&found, named[0].expr.unwrap()).kind
    else {
        panic!("the named input must receive the product");
    };
    assert_eq!(
        (refers(&found, lhs), refers(&found, rhs)),
        ("x".into(), "y".into())
    );
    assert_eq!(named[1].expr, None);
    assert_eq!(refers(&found, named[2].expr.unwrap()), "c");
    let excess = plain("module s(input a); endmodule module m; s u(,); endmodule");
    assert!(has(&problems(&excess, Severity::Error), "more connections"));
}

#[test]
fn literal_values_and_sizing_survive_a_diagnostic_round_trip() {
    let literals = [
        "'1",
        "1'b1",
        "'0",
        "'x",
        "'z",
        "8'O10",
        "8'B10",
        "129'd340282366920938463463374607431768211456",
        "8'shff",
        "64'sh8000000000000000",
        "32'hffffffff",
        "64'hffffffffffffffff",
    ];
    let read = |tokens: &[&str]| {
        systemverilog(&format!(
            "module m; wire [128:0] y; {} endmodule",
            tokens
                .iter()
                .map(|text| format!("assign y = {text}; "))
                .collect::<String>()
        ))
    };
    let found = read(&literals);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let values: Vec<_> = assigns(&found, "m")
        .into_iter()
        .map(|(_, rhs)| rhs)
        .collect();
    assert_eq!(
        expr(&found, values[0]).kind,
        Const(Const::Fill(iapyx_value::Bit::One))
    );
    assert_eq!(integer(&found, values[1]), (1, "1".to_owned(), false));
    assert_eq!(integer(&found, values[5]), (8, bits(8, 8), false));
    assert_eq!(integer(&found, values[6]), (8, bits(8, 2), false));
    assert_eq!(
        integer(&found, values[7]),
        (129, format!("1{}", "0".repeat(128)), false)
    );
    let texts: Vec<_> = values
        .iter()
        .map(|id| found.design.expr_text(*id))
        .collect();
    assert_eq!(
        [&texts[0], &texts[2], &texts[3], &texts[4]],
        ["'1", "'0", "'x", "'z"]
    );
    let again = read(&texts.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(again.diagnostics.is_empty(), "{}", again.render());
    for (before, (_, after)) in values.into_iter().zip(assigns(&again, "m")) {
        assert_eq!(expr(&found, before).kind, expr(&again, after).kind);
    }
}

#[test]
fn literal_bounds_keep_their_value_and_dimension_order() {
    use iapyx::design::Dim;
    let found = systemverilog(concat!(
        "module m; logic [4'd7:0] bus; int arr[4]; ",
        "logic [4'shf:-4'd2] neg; logic ['1:0] fill; ",
        "logic [+4'd7:-129'sd2] operators; logic [+7:-2] ordinary; ",
        "logic [+9223372036854775807:-9223372036854775808] decimal; ",
        "logic [64'sh7fff_ffff_ffff_ffff:64'sh8000_0000_0000_0000] full; endmodule",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let ty = |path| {
        found
            .design
            .r#type(found.design.object(object(&found, path)).ty)
    };
    assert_eq!(ty("m.bus").width(), Some(8));
    assert_eq!(ty("m.bus").packed, [Dim::new(7, 0)]);
    assert_eq!(ty("m.arr").unpacked, [Dim::new(0, 3)]);
    assert_eq!(ty("m.neg").packed, [Dim::new(-1, 14)]);
    assert_eq!(ty("m.fill").packed, [Dim::new(1, 0)]);
    assert_eq!(ty("m.operators").packed, [Dim::new(7, -2)]);
    assert_eq!(ty("m.ordinary").packed, [Dim::new(7, -2)]);
    assert_eq!(ty("m.decimal").packed, [Dim::new(i64::MAX, i64::MIN)]);
    assert_eq!(ty("m.full").packed[0].size(), 1u128 << 64);
    assert_eq!(ty("m.full").width(), None);
}

#[test]
fn event_operands_repeat_counts_and_nested_selects_remain_distinct() {
    let found = plain(concat!(
        "module m; reg a, b, clk, x, y; reg [7:0] bus, idx;\n",
        "always @(a * b) y <= repeat (3) @(posedge clk) x;\n",
        "wire w = bus[idx[0+:2]:0]; endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let (_, body) = procedural(&found, "m", 0);
    let StmtKind::Event {
        control,
        body: Some(assign),
    } = &stmt(&found, body).kind
    else {
        panic!("event control")
    };
    assert!(!control.implicit);
    assert_eq!(control.items.len(), 1);
    assert_eq!(found.design.expr_text(control.items[0].expr), "a * b");
    let StmtKind::Assign {
        control: Some(iapyx::design::TimingControl::Event(event)),
        ..
    } = &stmt(&found, *assign).kind
    else {
        panic!("intra-assignment event")
    };
    let count = event.repeat.unwrap();
    assert_eq!(integer(&found, count), (32, bits(32, 3), true));
    assert_eq!(event.items.len(), 1);
    assert_eq!(event.items[0].edge, Some(Edge::Posedge));
    assert_eq!(refers(&found, event.items[0].expr), "clk");
    assert!(stmt(&found, *assign).exprs().contains(&count));
    assert_eq!(
        found.design.stmt_text(*assign),
        "y <= repeat (3) @(posedge clk) x;"
    );
    let rhs = assigns(&found, "m")[0].1;
    let ExprKind::Select {
        select: Select::Part { left, .. },
        ..
    } = expr(&found, rhs).kind
    else {
        panic!("outer part select")
    };
    assert!(matches!(
        expr(&found, left).kind,
        ExprKind::Select {
            select: Select::Up { .. },
            ..
        }
    ));
}

#[test]
fn declaration_initialization_is_distinct_from_an_initial_block() {
    let found = systemverilog("module m; int n = 7; initial n = 7; endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let (init_kind, init) = procedural(&found, "m", 0);
    let (user_kind, user) = procedural(&found, "m", 1);
    assert_eq!(init_kind, Construct::VariableInit);
    assert_eq!(user_kind, Construct::Initial);
    assert_eq!(found.design.stmt_text(init), "n = 7;");
    assert_eq!(found.design.stmt_text(user), "n = 7;");
}

/// The default of an input port (IEEE 1800 §23.2.2.4) is the value the port
/// takes in an instance that leaves it unconnected: a continuous assignment
/// drives a net port, as a net declaration assignment does, and a variable
/// port takes its initializer. A connection, by order or by name, leaves no
/// default assignment, and the top-level instance reads like any other.
#[test]
fn an_input_port_default_applies_where_the_port_is_left_unconnected() {
    let found = systemverilog(concat!(
        "module leaf #(parameter W = 2, parameter logic [W-1:0] D = '1)\n",
        "             (input logic [W-1:0] a = D, input var logic [W-1:0] v = 2'b01,\n",
        "              input logic [W-1:0] c = '0, output logic [W-1:0] y);\n",
        "  assign y = a & v;\n",
        "endmodule\n",
        "module top(input logic [1:0] p = 2'b11);\n",
        "  logic [1:0] s, t, u;\n",
        "  leaf omitted ();\n",
        "  leaf #(.D(2'b10)) empty (.a(), .v());\n",
        "  leaf named (.a(s), .v(t), .c(u), .y());\n",
        "  leaf positional (s, t, u);\n",
        "  if (1) begin : g leaf generated (); end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let continuous = |path: &str| -> Vec<(String, ExprId)> {
        assigns(&found, path)
            .into_iter()
            .map(|(lhs, rhs)| (refers(&found, lhs), rhs))
            .collect()
    };
    let initializers = |path: &str| -> Vec<StmtId> {
        found
            .design
            .processes_of(instance(&found, path))
            .filter_map(|process| match &found.design.process(process).kind {
                ProcessKind::Procedural {
                    construct: Construct::VariableInit,
                    body,
                } => Some(*body),
                _ => None,
            })
            .collect()
    };
    let defaults =
        |path: &str| -> Vec<String> { continuous(path).into_iter().map(|(lhs, _)| lhs).collect() };
    for path in ["top.omitted", "top.empty", "top.g.generated"] {
        assert_eq!(defaults(path), ["a", "c", "y"].map(str::to_owned), "{path}");
        let initialized = initializers(path);
        let [init] = initialized.as_slice() else {
            panic!("`{path}` does not hold one initializer: {initialized:?}")
        };
        let StmtKind::Assign { lhs, rhs, .. } = found.design.stmt(*init).kind else {
            panic!("`{path}` holds a statement that is no assignment");
        };
        assert_eq!(refers(&found, lhs), "v", "{path}");
        assert_eq!(integer(&found, rhs), (2, "01".to_owned(), false), "{path}");
    }
    for path in ["top.named", "top.positional"] {
        assert_eq!(defaults(path), ["y"].map(str::to_owned), "{path}");
        assert!(initializers(path).is_empty(), "{path}");
    }
    assert_eq!(defaults("top"), ["p"].map(str::to_owned));
    assert!(initializers("top").is_empty());
    // The default is read in each instance: `a = D` names the parameter of
    // that instance, which the override gave `2'b10`.
    for (path, value) in [("top.omitted", 3), ("top.empty", 2)] {
        let Ref(parameter) = expr(&found, continuous(path)[0].1).kind else {
            panic!("`{path}.a` is not driven by a name");
        };
        let object = found.design.object(parameter);
        assert_eq!(object.name, "D", "{path}");
        let ObjKind::Param { value: taken, .. } = &object.kind else {
            panic!("`{path}.D` is not a parameter");
        };
        assert_eq!(taken.as_ref(), Some(&Const::int(value, 2, false)), "{path}");
    }
}

#[test]
fn combined_time_declarations_and_resetall_restore_the_right_defaults() {
    let found = systemverilog(concat!(
        "timeunit 1ns/1ps;\n",
        "module unit_scope; endmodule\n",
        "`timescale 1ms/1us\n",
        "`default_nettype none\n",
        "module local_scope; timeunit 10ns/1ps; endmodule\n",
        "`resetall\n",
        "module restored; assign w = 1; endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let scale = |path| {
        found
            .design
            .instance(instance(&found, path))
            .time_scale
            .unwrap()
            .to_string()
    };
    assert_eq!(scale("unit_scope"), "1ns/1ps");
    assert_eq!(scale("local_scope"), "10ns/1ps");
    assert_eq!(scale("restored"), "1ns/1ps");
    assert_eq!(
        found.design.object(object(&found, "restored.w")).kind,
        ObjKind::Net(NetType::Wire)
    );
}

#[test]
fn port_kind_uses_direction_and_explicit_kind() {
    let found = systemverilog(concat!(
        "`default_nettype tri\n",
        "module m(input logic a, inout logic b, output logic c, input var logic d, ",
        "output [3:0] e, output wire logic f, bit g, h); endmodule",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, kind, dir) in [
        ("m.a", ObjKind::Net(NetType::Tri), Direction::Input),
        ("m.b", ObjKind::Net(NetType::Tri), Direction::Inout),
        ("m.c", ObjKind::Var, Direction::Output),
        ("m.d", ObjKind::Var, Direction::Input),
        ("m.e", ObjKind::Net(NetType::Tri), Direction::Output),
        ("m.f", ObjKind::Net(NetType::Wire), Direction::Output),
        ("m.g", ObjKind::Var, Direction::Output),
        ("m.h", ObjKind::Var, Direction::Output),
    ] {
        let port = found.design.object(object(&found, name));
        assert_eq!((&port.kind, port.port), (&kind, Some(dir)), "{name}");
    }
    let found = systemverilog("module r(input logic first, ref logic a); s u(a); endmodule module s(ref logic b); endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let declaration = object(&found, "r.a");
    let port = found.design.object(declaration);
    assert_eq!(port.port, Some(Direction::Ref));
    assert_eq!(port.kind, ObjKind::Var);
    assert_eq!(
        found.design.variable_storage(object(&found, "r.u.b")),
        Some(declaration)
    );
}

#[test]
fn an_ansi_output_initializer_lowers_to_a_variable_initialization() {
    let found = plain("module m(output reg q = 1); endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let (kind, body) = procedural(&found, "m", 0);
    assert_eq!(kind, Construct::VariableInit);
    assert_eq!(found.design.stmt_text(body), "q = 1;");
}

/// An `input`, an `inout` and an `output` net declared in the body of a
/// module whose header lists names take names alone, so an initializer of one
/// is an error at the initializer, in a port left unconnected as in one an
/// instance connects (IEEE 1364-2005 A.2.1.2; IEEE 1800-2017 A.2.1.2). The
/// verdicts are Icarus Verilog 13.0's on 2026-12-19; Verilator 5.054 reads
/// the input and the output nets as defaults it drives, and refuses the inout.
#[test]
fn a_non_ansi_port_initializer_is_an_error_at_the_initializer() {
    let input = |name: &str| {
        format!(
            "the non-ANSI `input` port `{name}` takes no initializer \
             (IEEE 1364-2005 A.2.1.2; IEEE 1800 A.2.1.2)"
        )
    };
    let output = |name: &str| {
        format!(
            "the non-ANSI `output` port `{name}` is a net and takes no initializer: \
             only an output variable takes one (IEEE 1364-2005 A.2.1.2)"
        )
    };
    let cases = [
        (
            concat!(
                "module m(a, y);\n",
                "  input wire [3:0] a = 4'h6;\n",
                "  output wire [3:0] y;\n",
                "endmodule\n",
            ),
            vec![format!("2:22: {}", input("a"))],
        ),
        (
            concat!("module m(a);\n", "  input a = 1'b0;\n", "endmodule\n"),
            vec![format!("2:11: {}", input("a"))],
        ),
        (
            concat!(
                "module m(a, b, y);\n",
                "  input wire [3:0] a = 4'h6, b = 4'h5;\n",
                "  output wire [3:0] y;\n",
                "endmodule\n",
            ),
            vec![
                format!("2:22: {}", input("a")),
                format!("2:32: {}", input("b")),
            ],
        ),
        (
            concat!(
                "module m(a, b, y);\n",
                "  input wire [3:0] a, b = 4'h5;\n",
                "  output wire [3:0] y;\n",
                "endmodule\n",
            ),
            vec![format!("2:25: {}", input("b"))],
        ),
        (
            concat!(
                "module m(y);\n",
                "  output wire [3:0] y = 4'h6;\n",
                "endmodule\n",
            ),
            vec![format!("2:23: {}", output("y"))],
        ),
        (
            concat!("module m(y);\n", "  output y = 1'b0;\n", "endmodule\n"),
            vec![format!("2:12: {}", output("y"))],
        ),
        (
            concat!(
                "module m(y);\n",
                "  output [3:0] y = 4'h6;\n",
                "endmodule\n"
            ),
            vec![format!("2:18: {}", output("y"))],
        ),
        (
            concat!("module m(y);\n", "  inout wire y = 1'b0;\n", "endmodule\n",),
            vec![
                "2:16: the non-ANSI `inout` port `y` takes no initializer (IEEE 1364-2005 A.2.1.2)"
                    .to_owned(),
            ],
        ),
    ];
    for (text, wanted) in &cases {
        for (found, file) in [(plain(text), "top.v"), (systemverilog(text), "top.sv")] {
            let errors = problems(&found, Severity::Error);
            assert_eq!(
                errors,
                wanted
                    .iter()
                    .map(|problem| format!("{file}:{problem}"))
                    .collect::<Vec<_>>(),
                "{text} read as {file}: {}",
                found.render()
            );
        }
    }
    for (text, wanted) in [
        (
            concat!(
                "module m(y);\n",
                "  output wire logic [3:0] y = 4'h6;\n",
                "endmodule\n",
            ),
            format!("top.sv:2:29: {}", output("y")),
        ),
        (
            concat!(
                "module m(a);\n",
                "  input logic [3:0] a = 4'h6;\n",
                "endmodule\n",
            ),
            format!("top.sv:2:23: {}", input("a")),
        ),
    ] {
        let found = systemverilog(text);
        assert!(
            problems(&found, Severity::Error).contains(&wanted),
            "{text}: {wanted:?} is not in {:?}",
            problems(&found, Severity::Error)
        );
    }
    // A name the port list does not hold is reported there, and its
    // initializer with it; the port nothing declares is reported as well.
    let found = plain(concat!(
        "module m(x);\n",
        "  input a = 1'b0;\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:2:9: `a` is not in the port list of the module".to_owned(),
            "top.v:1:10: the port `x` has no input, output or inout declaration".to_owned(),
            format!("top.v:2:11: {}", input("a")),
        ]
    );
    // The port is initialized in the module, so the error stands once,
    // whether an instance connects the port or leaves it out.
    let found = plain(concat!(
        "module leaf(a, y);\n",
        "  input wire [3:0] a = 4'h6;\n",
        "  output wire [3:0] y;\n",
        "  assign y = a;\n",
        "endmodule\n",
        "module top; wire [3:0] z, q; leaf u(, z), v(4'h3, q); endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [format!("top.v:2:22: {}", input("a"))]
    );
}

/// An output variable declared in the body of a module whose header lists
/// names takes an initializer, the declaration assignment of a variable
/// (IEEE 1364-2005 A.2.1.2): it initializes the port of each instance, as the
/// initializer of an output declared in a header does. Icarus Verilog 13.0 and
/// Verilator 5.054 each read `output reg [3:0] y = 4'h6;` on 2026-12-19,
/// printing `z=0110`; Icarus Verilog 13.0 reads `output integer y = 6;` too.
#[test]
fn a_non_ansi_output_variable_initializer_initializes_the_port() {
    let found = plain(concat!(
        "module m(y);\n",
        "  output reg [3:0] y = 4'h6;\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    let (kind, body) = procedural(&found, "m", 0);
    assert_eq!(
        (kind, found.design.stmt_text(body)),
        (Construct::VariableInit, "y = 4'd6;".to_owned())
    );
    // An output with an explicit data type is a variable (IEEE 1800 §23.2.2.3).
    for (text, statement) in [
        (
            concat!(
                "module m(y);\n",
                "  output logic [3:0] y = 4'h6;\n",
                "endmodule\n",
            ),
            "y = 4'd6;",
        ),
        (
            concat!("module m(y);\n", "  output integer y = 6;\n", "endmodule\n"),
            "y = 6;",
        ),
    ] {
        let found = systemverilog(text);
        assert!(!found.has_errors(), "{text}: {}", found.render());
        let (kind, body) = procedural(&found, "m", 0);
        assert_eq!(
            (kind, found.design.stmt_text(body)),
            (Construct::VariableInit, statement.to_owned()),
            "{text}"
        );
    }
    // Each instance initializes its own port, and a declaration without an
    // initializer adds no process.
    let found = plain(concat!(
        "module leaf(y);\n",
        "  output reg [3:0] y = 4'h6;\n",
        "endmodule\n",
        "module bare(y);\n",
        "  output reg [3:0] y;\n",
        "endmodule\n",
        "module top;\n",
        "  wire [3:0] p, q, r;\n",
        "  leaf a(p), b(q);\n",
        "  bare c(r);\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    for path in ["top.a", "top.b"] {
        let processes: Vec<_> = found.design.processes_of(instance(&found, path)).collect();
        assert_eq!(processes.len(), 1, "{path}");
        let ProcessKind::Procedural { construct, body } = found.design.process(processes[0]).kind
        else {
            panic!("{path} holds no variable initialization");
        };
        assert_eq!(
            (construct, found.design.stmt_text(body)),
            (Construct::VariableInit, "y = 4'd6;".to_owned())
        );
    }
    assert!(
        found
            .design
            .processes_of(instance(&found, "top.c"))
            .next()
            .is_none(),
        "{}",
        found.render()
    );
}

#[test]
fn a_non_ansi_output_variable_initializer_requires_a_constant_in_verilog_2005() {
    let source = concat!(
        "module leaf(a, y, q);\n",
        "  parameter P = 1'b1;\n",
        "  input wire a;\n",
        "  output reg y = a, q = P;\n",
        "endmodule\n",
        "module top; wire z, w; leaf u(1'b1, z, w); endmodule\n",
    );
    let verilog = plain(source);
    assert_eq!(
        problems(&verilog, Severity::Error),
        [
            "top.v:4:18: `a` is a variable: a constant expression may only read parameters, \
          localparams, specparams, genvars and the members of enums"
        ]
    );
    let sv = systemverilog(source);
    assert!(!sv.has_errors(), "{}", sv.render());
    for (found, expected) in [
        (&verilog, &["q = P;"][..]),
        (&sv, &["y = a;", "q = P;"][..]),
    ] {
        assert_eq!(
            found.design.processes_of(instance(found, "top.u")).count(),
            expected.len()
        );
        for (index, &statement) in expected.iter().enumerate() {
            let (kind, body) = procedural(found, "top.u", index);
            assert_eq!(kind, Construct::VariableInit);
            assert_eq!(found.design.stmt_text(body), statement);
        }
    }
}

#[test]
fn a_non_ansi_output_initializer_can_read_an_earlier_specparam_in_verilog_2005() {
    for rhs in [
        "D",
        "D[3:0]",
        "D + 1",
        "1 ? D : 0",
        "$signed(D)",
        "{D{1'b1}}",
    ] {
        let source = format!(
            "module leaf(y); specparam D = 5; output reg [3:0] y = {rhs}; endmodule\n\
             module top; wire [3:0] z; leaf u(z); endmodule"
        );
        let found = plain(&source);
        assert!(!found.has_errors(), "{source}\n{}", found.render());
        let (kind, body) = procedural(&found, "top.u", 0);
        assert_eq!(kind, Construct::VariableInit);
        let mut objects = Vec::new();
        references(&found, body, &mut objects);
        assert_eq!(
            objects,
            [object(&found, "top.u.y"), object(&found, "top.u.D")],
            "{rhs}"
        );
    }

    let forward = plain("module m(y); output reg y = D; specparam D = 1; endmodule");
    assert_eq!(
        problems(&forward, Severity::Error),
        ["top.v:1:29: `D` is used before its specparam declaration"]
    );
}

#[test]
fn a_single_pull_strength_is_kept() {
    let found = plain("module m(inout a, inout b); pullup (strong1) u(a); pullup v(b); endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let drives: Vec<_> = design
        .processes_of(instance(&found, "m"))
        .filter_map(|process| match &design.process(process).kind {
            ProcessKind::Gate { drive, .. } => Some(drive.map(|d| (d.strength0, d.strength1))),
            _ => None,
        })
        .collect();
    assert_eq!(
        drives,
        [
            Some((
                iapyx::design::Strength::HighZ,
                iapyx::design::Strength::Strong
            )),
            None
        ]
    );
}

/// What an instance connects to each port of its definition, in order.
fn connections(found: &Elaborated, path: &str) -> Vec<Option<String>> {
    found
        .design
        .instance(instance(found, path))
        .connections
        .iter()
        .map(|connection| connection.expr.map(|expr| found.design.expr_text(expr)))
        .collect()
}

#[test]
fn a_port_named_apart_from_its_object_binds_the_object() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-19. Verilator 5.050
    // refuses the header form with `Unsupported: complex ports`.
    let found = plain(concat!(
        "module leaf(.EXT(a), .OUT(y), .DATA(d), .same(same), e);\n",
        "  input a;\n",
        "  output reg y;\n",
        "  input [3:0] d;\n",
        "  input same;\n",
        "  input e;\n",
        "  always @* y = a ^ d[0] ^ same ^ e;\n",
        "endmodule\n",
        "module top;\n",
        "  reg src, same_in, e_in;\n",
        "  wire [3:0] data;\n",
        "  reg out;\n",
        "  leaf u(.EXT(src), .OUT(out), .DATA(data), .same(same_in), .e(e_in));\n",
        "  leaf v(src, out, data, same_in, e_in);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let design = &found.design;
    let leaf = design.def(design.instance(instance(&found, "top.u")).def);
    let ports = |leaf: &iapyx::design::Def| -> Vec<(String, Option<String>, Option<Direction>)> {
        leaf.ports
            .iter()
            .map(|port| (port.name.clone(), port.object.clone(), port.direction))
            .collect()
    };
    assert_eq!(
        ports(leaf),
        [
            (
                "EXT".to_owned(),
                Some("a".to_owned()),
                Some(Direction::Input)
            ),
            (
                "OUT".to_owned(),
                Some("y".to_owned()),
                Some(Direction::Output)
            ),
            (
                "DATA".to_owned(),
                Some("d".to_owned()),
                Some(Direction::Input)
            ),
            ("same".to_owned(), None, Some(Direction::Input)),
            ("e".to_owned(), None, Some(Direction::Input)),
        ]
    );
    // The object is the one the body declares under the internal name, with
    // the type and the direction of its declarations.
    for (path, kind, ty, direction) in [
        (
            "top.u.a",
            ObjKind::Net(NetType::Wire),
            "logic",
            Direction::Input,
        ),
        ("top.u.y", ObjKind::Var, "logic", Direction::Output),
        (
            "top.u.d",
            ObjKind::Net(NetType::Wire),
            "logic [3:0]",
            Direction::Input,
        ),
        (
            "top.u.same",
            ObjKind::Net(NetType::Wire),
            "logic",
            Direction::Input,
        ),
        (
            "top.u.e",
            ObjKind::Net(NetType::Wire),
            "logic",
            Direction::Input,
        ),
    ] {
        let object = design.object(object(&found, path));
        assert_eq!(
            (&object.kind, object.port),
            (&kind, Some(direction)),
            "{path}"
        );
        assert_eq!(design.r#type(object.ty).to_string(), ty, "{path}");
    }
    // The name an instance connects the port by names no object.
    for external in ["top.u.EXT", "top.u.OUT", "top.u.DATA"] {
        assert!(design.find(external).is_none(), "{external}");
    }
    assert_eq!(names(&found, "top.u"), ["a", "y", "d", "same", "e"]);
    // An instance connects the port by the name of the port, and the
    // connection reaches the object: the design is the one the header
    // that repeats the object's names gives.
    assert_eq!(
        connections(&found, "top.u"),
        [
            Some("src".to_owned()),
            Some("out".to_owned()),
            Some("data".to_owned()),
            Some("same_in".to_owned()),
            Some("e_in".to_owned()),
        ]
    );
    assert_eq!(connections(&found, "top.u"), connections(&found, "top.v"));
    // The processes of each instance name the objects of that instance.
    for path in ["top.u", "top.v"] {
        let (_, body) = procedural(&found, path, 0);
        let StmtKind::Event {
            body: Some(inner), ..
        } = found.design.stmt(body).kind
        else {
            panic!("expected the event control of {path}");
        };
        let StmtKind::Assign { lhs, rhs, .. } = found.design.stmt(inner).kind else {
            panic!("expected the assignment of {path}");
        };
        assert_eq!(found.design.stmt_text(inner), "y = a ^ d[0] ^ same ^ e;");
        let mut pending = vec![lhs, rhs];
        let mut read = Vec::new();
        while let Some(id) = pending.pop() {
            match &found.design.expr(id).kind {
                Ref(object) => read.push(format!("{path}.{}", found.design.object(*object).name)),
                ExprKind::Select { base, .. } => pending.push(*base),
                _ => pending.extend(found.design.expr(id).operands()),
            }
        }
        read.sort();
        read.dedup();
        let wanted: Vec<String> = ["a", "d", "e", "same", "y"]
            .map(|name| format!("{path}.{name}"))
            .to_vec();
        assert_eq!(read, wanted, "{path}");
    }
}

#[test]
fn a_port_named_apart_from_its_object_agrees_with_the_declarations_of_the_object() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-19.
    let agreed = [
        (
            "module leaf(.EXT(a)); input a; wire a; endmodule",
            "leaf.a",
            "wire logic input",
        ),
        (
            "module leaf(.EXT(a)); input [3:0] a; wire [3:0] a; endmodule",
            "leaf.a",
            "wire logic [3:0] input",
        ),
        (
            "module leaf(.EXT(a)); input a; tri a; endmodule",
            "leaf.a",
            "tri logic input",
        ),
        (
            "module leaf(.OUT(y)); output y; reg y; endmodule",
            "leaf.y",
            "var logic output",
        ),
        (
            "module leaf(.OUT(y)); output reg [3:0] y; endmodule",
            "leaf.y",
            "var logic [3:0] output",
        ),
        (
            "module leaf(.IO(z)); inout wire z; endmodule",
            "leaf.z",
            "wire logic inout",
        ),
    ];
    for (text, path, wanted) in agreed {
        let found = plain(text);
        assert!(!found.has_errors(), "{text}: {}", found.render());
        assert!(found.design.is_complete(), "{text}: {}", found.render());
        let object = found.design.object(object(&found, path));
        assert_eq!(
            format!(
                "{} {} {}",
                match &object.kind {
                    ObjKind::Net(net) => net.to_string(),
                    ObjKind::Var => "var".to_owned(),
                    kind => panic!("{kind:?}"),
                },
                found.design.r#type(object.ty),
                object
                    .port
                    .map_or_else(String::new, |port| port.to_string())
            ),
            wanted,
            "{text}"
        );
    }
    // Two ports may bind one object, as Icarus Verilog reads them.
    let found = plain(concat!(
        "module leaf(.EXT(a), .OTHER(a), .THIRD(a)); input a; endmodule\n",
        "module top; reg x, y, z; leaf u(.EXT(x), .OTHER(y), .THIRD(z)); endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(names(&found, "top.u"), ["a"]);
    assert_eq!(
        connections(&found, "top.u"),
        [
            Some("x".to_owned()),
            Some("y".to_owned()),
            Some("z".to_owned())
        ]
    );
    let leaf = found
        .design
        .def(found.design.instance(instance(&found, "top.u")).def);
    assert_eq!(
        leaf.ports
            .iter()
            .map(|port| (port.object.as_deref(), port.direction))
            .collect::<Vec<_>>(),
        [(Some("a"), Some(Direction::Input)); 3]
    );
    // The object is declared under the internal name alone: the body
    // declares that one, and an instance connects the port by the other.
    for (text, wanted) in [
        (
            "module leaf(.EXT(a)); input c; endmodule",
            "top.v:1:29: `c` is not in the port list of the module",
        ),
        (
            "module leaf(.EXT(a)); input c; endmodule",
            "top.v:1:13: the port `EXT` has no input, output or inout declaration",
        ),
        (
            "module leaf(.EXT(a)); input EXT; endmodule",
            "top.v:1:29: `EXT` is not in the port list of the module",
        ),
        (
            "module leaf(.EXT(a)); input a; reg a; endmodule",
            "top.v:1:36: the input port `a` is also declared as a variable",
        ),
        (
            "module leaf(.EXT(a)); input [3:0] a; wire a; endmodule",
            "top.v:1:43: the port `a` has a range in its input declaration and none in its net or variable declaration",
        ),
        (
            "module leaf(.EXT(a)); input a; output a; endmodule",
            "top.v:1:39: `a` is declared twice as a port",
        ),
        (
            "module leaf(.EXT(a)); input a; endmodule module top; reg x; leaf u(.a(x)); endmodule",
            "top.v:1:68: the module `leaf` has no port `a`",
        ),
        (
            "module leaf(.EXT(a)); input a; wire w = a; initial $display(\"%b\", EXT); endmodule module top; reg x; leaf u(.EXT(x)); endmodule",
            "top.v:1:67: nothing declares `EXT`",
        ),
    ] {
        let found = plain(text);
        let errors = problems(&found, Severity::Error);
        assert!(
            errors.iter().any(|error| error == wanted),
            "{text}: wanted {wanted:?} in {errors:#?}"
        );
    }
}

#[test]
fn a_port_named_apart_from_its_object_connects_by_the_port_name() {
    // `.*` connects a port to the net or the variable of the port's name
    // (IEEE 1800 clause 23), the external one, as Icarus Verilog 13.0 reads
    // it; Verilator refuses the header form.
    for found in [
        systemverilog(concat!(
            "module leaf(.EXT(a), .OUT(y));\n",
            "  input logic a;\n",
            "  output logic y;\n",
            "  assign y = ~a;\n",
            "endmodule\n",
            "module top;\n",
            "  logic EXT, OUT, src, out;\n",
            "  leaf u(.*);\n",
            "  leaf v(.EXT, .OUT);\n",
            "  leaf w(src, out);\n",
            "  leaf x(.OUT(out), .EXT(src));\n",
            "endmodule\n",
        )),
        plain(concat!(
            "module leaf(.EXT(a), .OUT(y));\n",
            "  input a;\n",
            "  output y;\n",
            "  assign y = ~a;\n",
            "endmodule\n",
            "module top;\n",
            "  wire EXT, OUT, src, out;\n",
            "  leaf u(.EXT(EXT), .OUT(OUT));\n",
            "  leaf v(.EXT, .OUT);\n",
            "  leaf w(src, out);\n",
            "  leaf x(.OUT(out), .EXT(src));\n",
            "endmodule\n",
        )),
    ] {
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{}", found.render());
        for path in ["top.u", "top.v"] {
            assert_eq!(
                connections(&found, path),
                [Some("EXT".to_owned()), Some("OUT".to_owned())],
                "{path}"
            );
        }
        for path in ["top.w", "top.x"] {
            assert_eq!(
                connections(&found, path),
                [Some("src".to_owned()), Some("out".to_owned())],
                "{path}"
            );
        }
    }
    // The top-level instance and an instance in a generate block read the
    // same.
    let found = plain(concat!(
        "module leaf(.EXT(a)); input a; wire y = ~a; endmodule\n",
        "module top(.DATA(d));\n",
        "  input d;\n",
        "  wire w = d;\n",
        "  generate if (1) begin : g leaf u(.EXT(d)); end endgenerate\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(connections(&found, "top.g.u"), [Some("d".to_owned())]);
    let input = found.design.object(object(&found, "top.d"));
    assert_eq!(input.port, Some(Direction::Input));
}

#[test]
fn a_ref_port_named_apart_from_its_object_binds_its_actual() {
    let found = systemverilog(concat!(
        "module leaf(.EXT(a)); ref int a; initial a = 1; endmodule\n",
        "module top; int x; leaf u(.EXT(x)); endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let formal = object(&found, "top.u.a");
    assert_eq!(found.design.object(formal).port, Some(Direction::Ref));
    assert_eq!(
        found.design.variable_storage(formal),
        Some(object(&found, "top.x"))
    );
    let (_, body) = procedural(&found, "top.u", 0);
    let StmtKind::Assign { lhs, .. } = found.design.stmt(body).kind else {
        panic!("expected the assignment of top.u");
    };
    assert_eq!(refers(&found, lhs), "a");
}

#[test]
fn port_aliases_share_ref_storage_only_when_the_owners_agree() {
    for (header, conflict) in [(".A(p), .B(p)", ".B(y)"), (".B(p), .A(p)", ".A(x)")] {
        let source = format!(
            "module leaf({header}); ref int p; initial p = 1; endmodule\n\
             module mid(ref int x, y); leaf u(.A(x), .B(y)); endmodule\n\
             module top; int a, b; mid same(a, a), different(a, b); endmodule"
        );
        let found = systemverilog(&source);
        let [error] = found.diagnostics.as_slice() else {
            panic!("{}", found.render())
        };
        assert_eq!(error.code, Code::Connection);
        assert!(error.message.contains("must connect to the same variable"));
        let loc = error.loc.unwrap();
        assert_eq!(&source[loc.start as usize..loc.end as usize], conflict);
        let storage = |path| found.design.variable_storage(object(&found, path));
        assert_eq!(storage("top.same.u.p"), Some(object(&found, "top.a")));
        assert_eq!(storage("top.different.u.p"), None);
        assert_eq!(connections(&found, "top.different.u"), [None, None]);
    }
}

#[test]
fn port_aliases_reserve_only_the_object_name_for_generate_scopes() {
    for (external, internal, block) in [
        ("genblk1", "sig", "genblk1"),
        ("sig", "genblk1", "genblk01"),
        ("sig", "\\genblk1 ", "genblk01"),
    ] {
        let found = plain(&format!(
            "module marker; endmodule\n\
             module leaf(.{external}({internal})); input {internal};\n\
               generate if (1) begin marker u(); end endgenerate\n\
             endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        instance(&found, &format!("leaf.{block}.u"));
    }
}

#[test]
fn port_aliases_match_escaped_names_in_declarations_and_connections() {
    for (port, pin, object_name, direction, data) in [
        ("E", "\\E ", "\\sig ", "sig", "sig"),
        ("\\E ", "E", "sig", "\\sig ", "\\sig "),
    ] {
        let found = plain(&format!(
            "module leaf(.{port}({object_name})); output [3:0] {direction}; reg [3:0] {data}; endmodule\n\
             module top; wire [3:0] x; leaf u(.{pin}(x)); endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let obj = found.design.object(object(&found, "top.u.sig"));
        assert_eq!(
            (obj.port, &obj.kind),
            (Some(Direction::Output), &ObjKind::Var)
        );
        assert_eq!(found.design.r#type(obj.ty).to_string(), "logic [3:0]");
        assert_eq!(connections(&found, "top.u"), [Some("x".to_owned())]);
    }
}

#[test]
fn port_aliases_require_a_port_declaration_even_when_a_parameter_exists() {
    let source = "module leaf(.EXT(P)); parameter P = 1; endmodule";
    let found = plain(source);
    let [error] = found.diagnostics.as_slice() else {
        panic!("{}", found.render())
    };
    assert_eq!(error.code, Code::Port);
    assert!(error
        .message
        .contains("has no input, output or inout declaration"));
    let loc = error.loc.unwrap();
    assert_eq!(&source[loc.start as usize..loc.end as usize], ".EXT(P)");
}

#[test]
fn port_aliases_reject_a_comma_between_the_parentheses() {
    for arguments in ["q,", "q,q"] {
        let source = format!("module leaf(.A({arguments})); input q; endmodule");
        for found in [plain(&source), systemverilog(&source)] {
            let error = found
                .diagnostics
                .iter()
                .find(|error| error.code == Code::Syntax)
                .unwrap_or_else(|| panic!("{}", found.render()));
            let loc = error.loc.unwrap();
            assert_eq!(&source[loc.start as usize..loc.end as usize], ",");
        }
    }
}

#[test]
fn a_port_bound_to_an_empty_pair_of_parentheses_or_an_expression_is_reported() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-19: it refuses an
    // empty pair of parentheses and an expression in the parentheses, each
    // with a syntax error. A concatenation in the parentheses is read
    // (`a_concatenation_in_a_port_of_the_header_binds_its_references`).
    let found = plain(concat!(
        "module leaf(.E(), .X(p + q), .COND({p,q} ? p : q), .IN(i));\n",
        "  input p, q, i;\n",
        "endmodule\n",
    ));
    assert!(!found.design.is_complete(), "{}", found.render());
    assert_eq!(found.unsupported().collect::<Vec<_>>(), [Section::Ports; 3]);
    assert_eq!(selects(&found, "leaf"), [None, None, None, None]);
    let reported = problems(&found, Severity::Error);
    for message in [
        "the port `.E` with an empty pair of parentheses",
        "the port `.X` bound to an expression",
        "the port `.COND` bound to an expression",
    ] {
        assert!(has(&reported, message), "{message} in {reported:#?}");
    }
}

#[test]
fn expression_text_reparses_to_the_same_expression() {
    let found = plain("module m; real r; initial begin r = 1.0 / 2; r = -(-2); end endmodule");
    let (_, body) = procedural(&found, "m", 0);
    let text = found.design.stmt_text(body);
    assert!(text.contains("1.0 / 2"), "{text}");
    assert!(!text.contains("--"), "{text}");
    let again = plain(&format!("module m; real r; initial {text} endmodule"));
    assert!(again.diagnostics.is_empty(), "{}", again.render());
}

#[test]
fn a_comment_after_a_timescale_directive_is_not_part_of_it() {
    let found = preprocessed(
        &[(
            "top.v",
            "`timescale 1ns/1ps // timescale\nmodule top; endmodule\n",
        )],
        &["top.v"],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
}

#[test]
fn an_input_port_default_drives_only_the_instances_that_leave_it_unconnected() {
    let found = systemverilog(concat!(
        "module child(input logic a = 1'b1, output wire q); assign q = a; endmodule\n",
        "module top; wire connected, openport;\n",
        "  child u(1'b0, connected), v(, openport);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (path, drives_a) in [("top.u", false), ("top.v", true)] {
        let found_one =
            found
                .design
                .processes_of(instance(&found, path))
                .any(|process| match &found.design.process(process).kind {
                    ProcessKind::Continuous { assigns, .. } => assigns.iter().any(|assign| {
                        found.design.expr_text(assign.lhs) == "a"
                            && found.design.expr_text(assign.rhs) == "1'd1"
                    }),
                    _ => false,
                });
        assert_eq!(found_one, drives_a, "{path}");
    }
    // IEEE 1364-2005 A.2.1.2 gives an initializer to an output variable
    // alone.
    let verilog = plain("module m(input a = 1'b1); endmodule");
    assert!(problems(&verilog, Severity::Error)
        .iter()
        .any(|problem| problem.contains("only an output variable may have a port initializer")));
}

#[test]
fn input_port_defaults_require_a_constant_even_when_connected() {
    for (default, error) in [
        (
            "MISSING",
            "`MISSING` is not a name this scope knows",
        ),
        ("signal", "`signal` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums"),
        ("T", "an input port default requires a value expression"),
    ] {
        for actual in [".a(1'b0)", ".a()", ""] {
            let program = format!(
                "module leaf #(parameter type T = logic)\n\
                 (input wire signal, input wire a = {default}); endmodule\n\
                 module top; leaf u({actual}); endmodule"
            );
            let found = systemverilog(&program);
            let errors = problems(&found, Severity::Error);
            assert_eq!(errors, [format!("top.sv:2:36: {error}")], "{program}");
            assert_eq!(
                found.design.processes_of(instance(&found, "top.u")).count(),
                0,
                "{program}"
            );
        }
    }
}

/// The part of its object each port of an instance binds, as Verilog
/// writes it; `None` for a port that binds the whole object.
fn selects(found: &Elaborated, path: &str) -> Vec<Option<String>> {
    let design = &found.design;
    let id = instance(found, path);
    (0..design.def(design.instance(id).def).ports.len())
        .map(|index| {
            design
                .port_select(id, index)
                .map(|expr| design.expr_text(expr))
        })
        .collect()
}

#[test]
fn a_select_in_a_port_of_the_header_binds_the_selected_bits() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-20. It reads a
    // plain select port `bus[1]` without a name, connected by position
    // alone, and an alias select port `.SEL(v[3:0])` by its name. Verilator
    // 5.050 binds the whole object of a plain select and refuses the alias
    // form with `Unsupported: complex ports`.
    let found = plain(concat!(
        "module leaf(bus[1], bus[3:2], .SEL(v[3:0]), .OUT(y[1]), .IO(io[2:1]));\n",
        "  input [3:0] bus;\n",
        "  input [7:0] v;\n",
        "  output reg [3:0] y;\n",
        "  inout wire [3:0] io;\n",
        "  always @* y = bus;\n",
        "endmodule\n",
        "module top;\n",
        "  reg [3:0] x;\n",
        "  reg [7:0] w;\n",
        "  wire z;\n",
        "  wire [1:0] t;\n",
        "  leaf u(x[0], x[3:2], w, z, t);\n",
        "  leaf v(1'b1, 2'b10, 8'h55, , );\n",
        "  leaf named(.SEL(w), .OUT(z), .IO(t));\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let design = &found.design;
    let leaf = design.def(design.instance(instance(&found, "top.u")).def);
    // A plain select port has no name and names the object it selects
    // from; an alias select port keeps its name and names the object apart.
    fn ports(
        leaf: &iapyx::design::Def,
    ) -> Vec<(String, Option<String>, String, Option<Direction>)> {
        leaf.ports
            .iter()
            .map(|port| {
                (
                    port.name.clone(),
                    port.object.clone(),
                    port.object_name().to_owned(),
                    port.direction,
                )
            })
            .collect()
    }
    assert_eq!(
        ports(leaf),
        [
            (
                "".to_owned(),
                Some("bus".to_owned()),
                "bus".to_owned(),
                Some(Direction::Input)
            ),
            (
                "".to_owned(),
                Some("bus".to_owned()),
                "bus".to_owned(),
                Some(Direction::Input)
            ),
            (
                "SEL".to_owned(),
                Some("v".to_owned()),
                "v".to_owned(),
                Some(Direction::Input)
            ),
            (
                "OUT".to_owned(),
                Some("y".to_owned()),
                "y".to_owned(),
                Some(Direction::Output)
            ),
            (
                "IO".to_owned(),
                Some("io".to_owned()),
                "io".to_owned(),
                Some(Direction::Inout)
            ),
        ]
    );
    // Each object is declared once, whole, with the type and the direction
    // of its declarations.
    assert_eq!(names(&found, "top.u"), ["bus", "v", "y", "io"]);
    for (path, kind, ty, direction) in [
        (
            "top.u.bus",
            ObjKind::Net(NetType::Wire),
            "logic [3:0]",
            Direction::Input,
        ),
        (
            "top.u.v",
            ObjKind::Net(NetType::Wire),
            "logic [7:0]",
            Direction::Input,
        ),
        ("top.u.y", ObjKind::Var, "logic [3:0]", Direction::Output),
        (
            "top.u.io",
            ObjKind::Net(NetType::Wire),
            "logic [3:0]",
            Direction::Inout,
        ),
    ] {
        let object = design.object(object(&found, path));
        assert_eq!(
            (&object.kind, object.port),
            (&kind, Some(direction)),
            "{path}"
        );
        assert_eq!(design.r#type(object.ty).to_string(), ty, "{path}");
    }
    // The part of the object each port binds, as an lvalue in the scope of
    // the instance.
    let bound = [
        Some("bus[1]".to_owned()),
        Some("bus[3:2]".to_owned()),
        Some("v[3:0]".to_owned()),
        Some("y[1]".to_owned()),
        Some("io[2:1]".to_owned()),
    ];
    assert_eq!(selects(&found, "top.u"), bound);
    assert_eq!(selects(&found, "top.v"), bound);
    for path in ["top.u", "top.v"] {
        let id = instance(&found, path);
        let ExprKind::Select { base, .. } = &design.expr(design.port_select(id, 1).unwrap()).kind
        else {
            panic!("{path} binds no select");
        };
        assert_eq!(
            design.expr(*base).kind,
            ExprKind::Ref(object(&found, &format!("{path}.bus"))),
            "the select is of the object of {path}"
        );
    }
    // A port the header does not select binds its whole object.
    let whole = plain(
        "module leaf(a, b); input a, b; endmodule module top; reg x, y; leaf u(x, y); endmodule",
    );
    assert_eq!(selects(&whole, "top.u"), [None, None]);
    // An instance connects a plain select port by position, and an alias
    // select port by its name.
    assert_eq!(
        connections(&found, "top.u"),
        [
            Some("x[0]".to_owned()),
            Some("x[3:2]".to_owned()),
            Some("w".to_owned()),
            Some("z".to_owned()),
            Some("t".to_owned()),
        ]
    );
    assert_eq!(
        connections(&found, "top.named"),
        [
            None,
            None,
            Some("w".into()),
            Some("z".into()),
            Some("t".into())
        ]
    );
    let again = connections(&found, "top.v");
    assert_eq!(
        (
            again[0].is_some(),
            again[1].is_some(),
            again[2].is_some(),
            again[3].clone(),
            again[4].clone()
        ),
        (true, true, true, None, None),
        "{again:#?}"
    );
    // The name of an alias select port names no object; the object of a
    // plain select port is the one the body declares.
    for external in ["top.u.SEL", "top.u.OUT", "top.u.IO"] {
        assert!(design.find(external).is_none(), "{external}");
    }
    for internal in ["top.u.bus", "top.u.v", "top.u.y", "top.u.io"] {
        assert!(
            matches!(design.find(internal), Some(Found::Object(_))),
            "{internal}"
        );
    }
    // The top-level instance binds its select ports too.
    let root =
        plain("module top(bus[1], .OUT(y[3:0])); input [3:0] bus; output [3:0] y; endmodule");
    assert!(root.diagnostics.is_empty(), "{}", root.render());
    assert_eq!(
        selects(&root, "top"),
        [Some("bus[1]".to_owned()), Some("y[3:0]".to_owned())]
    );
}

#[test]
fn a_select_in_a_port_of_the_header_reads_the_parameters_of_each_instance() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-20: it reads the
    // index and the bounds with the parameters each instance is given, and
    // refuses an index beyond the range in the instance that makes it so.
    let found = plain(concat!(
        "module leaf #(parameter I = 1, W = 2)(bus[I], v[W:1], w[W]);\n",
        "  input [3:0] bus, v, w;\n",
        "endmodule\n",
        "module top;\n",
        "  reg [3:0] x, y, z;\n",
        "  leaf #(2, 3) u(x, y, z);\n",
        "  leaf v(x, y, z);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (path, bound) in [
        ("top.u", ["bus[2]", "v[3:1]", "w[3]"]),
        ("top.v", ["bus[1]", "v[2:1]", "w[2]"]),
    ] {
        assert_eq!(
            selects(&found, path),
            bound.map(|s| Some(s.to_owned())),
            "{path}"
        );
    }
    // An index a parameter of one instance puts beyond the range is
    // reported in that instance alone, at the index.
    let found = plain(concat!(
        "module leaf #(parameter I = 1)(bus[I]);\n",
        "  input [3:0] bus;\n",
        "endmodule\n",
        "module top;\n",
        "  reg x, y;\n",
        "  leaf u(x);\n",
        "  leaf #(7) v(y);\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        ["top.v:1:36: index 7 of the port reference `bus` is out of range: 3 to 0".to_owned()],
        "{errors:#?}"
    );
    assert_eq!(selects(&found, "top.u"), [Some("bus[1]".to_owned())]);
    assert_eq!(selects(&found, "top.v"), [None]);
}

#[test]
fn header_port_selects_evaluate_string_literals_as_packed_integers() {
    let found = plain(r#"module leaf(bus["A"], .SEL(bus["B":"A"])); input [66:0] bus; endmodule"#);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        selects(&found, "leaf"),
        [Some("bus[65]".into()), Some("bus[66:65]".into())]
    );

    let source = r#"module leaf(bus["ABCDEFGHI"]); input [66:0] bus; endmodule"#;
    let found = plain(source);
    let [error] = found.diagnostics.as_slice() else {
        panic!("{}", found.render())
    };
    assert_eq!(error.code, Code::Port);
    assert!(error.message.contains("must be a known 64-bit integer"));
    let loc = error.loc.unwrap();
    assert_eq!(
        &source[loc.start as usize..loc.end as usize],
        r#""ABCDEFGHI""#
    );
    assert_eq!(selects(&found, "leaf"), [None]);
}

#[test]
fn header_port_selects_report_failed_evaluation_at_the_operand() {
    let source = "module leaf(bus[f(1)]); input [3:0] bus;
        function integer f(input integer x); f = missing; endfunction endmodule";
    let found = systemverilog(source);
    assert!(
        found.diagnostics.iter().any(|error| {
            error.code == Code::Port
                && error
                    .loc
                    .is_some_and(|loc| &source[loc.start as usize..loc.end as usize] == "f(1)")
        }),
        "{}",
        found.render()
    );
    assert_eq!(selects(&found, "leaf"), [None]);
}

#[test]
fn header_port_selects_bind_constant_casts_and_calls_per_instance() {
    let found = systemverilog(
        "module leaf #(parameter I=1)(bus[int'(I)], .SEL(bus[int'(I+1):next_bit(I-1)]));
           input [3:0] bus;
           function integer next_bit(input integer v); next_bit = v+1; endfunction
         endmodule
         module top; wire x; wire [1:0] y; leaf a(x,y); leaf #(2) b(x,y); endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (path, bit, part) in [
        ("top.a", "bus[1]", "bus[2:1]"),
        ("top.b", "bus[2]", "bus[3:2]"),
    ] {
        assert_eq!(selects(&found, path), [Some(bit.into()), Some(part.into())]);
    }
}

#[test]
fn header_port_selects_on_ref_formals_leave_the_actual_unbound() {
    let found = systemverilog(
        "module leaf(p[1], .SEL(q[2:1]), .WHOLE(r));
           ref logic [3:0] p, q, r;
         endmodule
         module top; logic [3:0] a; logic b; leaf u(a,b,a); leaf v(b,a,a); endmodule",
    );
    assert_eq!(
        found.unsupported().collect::<Vec<_>>(),
        [Section::Ports; 2],
        "{}",
        found.render()
    );
    assert_eq!(found.diagnostics.len(), 2, "{}", found.render());
    for path in ["top.u", "top.v"] {
        assert_eq!(connections(&found, path), [None, None, Some("a".into())]);
        for name in ["p", "q"] {
            assert_eq!(
                found
                    .design
                    .variable_storage(object(&found, &format!("{path}.{name}"))),
                None
            );
        }
        assert_eq!(
            found
                .design
                .variable_storage(object(&found, &format!("{path}.r"))),
            Some(object(&found, "top.a"))
        );
    }
}

#[test]
fn header_port_selects_reject_hierarchical_paths_without_splitting_the_port() {
    let source = "module leaf(a.b[1], ok); input a, b, ok; endmodule";
    let found = plain(source);
    assert!(
        found.diagnostics.iter().any(|error| {
            error.code == Code::Port
                && error
                    .loc
                    .is_some_and(|loc| &source[loc.start as usize..loc.end as usize] == "a.b[1]")
        }),
        "{}",
        found.render()
    );
    let design = &found.design;
    let ports = &design
        .def(design.instance(instance(&found, "leaf")).def)
        .ports;
    assert_eq!(
        ports
            .iter()
            .map(|port| port.object_name())
            .collect::<Vec<_>>(),
        ["", "ok"]
    );
}

#[test]
fn a_plain_select_port_connects_by_position_alone() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-20: a named
    // connection to a plain select port is `port ``bus'' is not a port of
    // u`, and a connection by `.*` is refused by a fault of the tool, so
    // nothing is connected here. An alias select port connects by name.
    let found = plain(concat!(
        "module leaf(bus[1], .SEL(v[1]));\n",
        "  input [3:0] bus, v;\n",
        "endmodule\n",
        "module top;\n",
        "  reg [3:0] bus, v, a, b;\n",
        "  reg SEL;\n",
        "  leaf u(.bus(bus), .SEL(v));\n",
        "  leaf w(.*);\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        ["top.v:7:10: the module `leaf` has no port `bus`".to_owned()],
        "{errors:#?}"
    );
    // `.*` finds no port of the name of the object of a plain select port,
    // and connects the alias select port to the net of its name.
    assert_eq!(connections(&found, "top.w"), [None, Some("SEL".to_owned())]);
    assert_eq!(
        selects(&found, "top.w"),
        [Some("bus[1]".to_owned()), Some("v[1]".to_owned())]
    );
}

#[test]
fn a_select_in_a_port_of_the_header_is_checked_against_the_range_of_its_object() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-20: it refuses a
    // reversed part select, an index and a part select out of range, and
    // an indexed part select and a second select as syntax errors; on a
    // select of a scalar, of an unknown index and of a negative index it
    // stops with a fault of the tool, so the standard decides. Verilator
    // 5.050 binds the whole object and refuses an indexed part select as
    // a syntax error.
    for (module, message) in [
        (
            "module leaf(u[0:1]); input [3:0] u; endmodule",
            "the part select `u[0:1]` of the header is reversed: `u` is declared `3:0`",
        ),
        (
            "module leaf(u[3:2]); input [0:3] u; endmodule",
            "the part select `u[3:2]` of the header is reversed: `u` is declared `0:3`",
        ),
        (
            "module leaf(a[7]); input [3:0] a; endmodule",
            "index 7 of the port reference `a` is out of range: 3 to 0",
        ),
        (
            "module leaf(.SEL(a[-1])); input [3:0] a; endmodule",
            "index -1 of the port reference `a` is out of range: 3 to 0",
        ),
        (
            "module leaf(a[5:0]); input [3:0] a; endmodule",
            "the part select `a[5:0]` of the header is out of range: 3 to 0",
        ),
        (
            "module leaf(a[0:4]); input [3:0] a; endmodule",
            "the part select `a[0:4]` of the header is out of range: 3 to 0",
        ),
        (
            "module leaf(y[32]); output y; integer y; endmodule",
            "index 32 of the port reference `y` is out of range: 31 to 0",
        ),
        (
            "module leaf(s[0]); input s; endmodule",
            "the port of the header selects a bit of `s`, which its declaration gives no range",
        ),
        (
            "module leaf(r[1]); input real r; endmodule",
            "the port of the header selects a bit of `r`, which its declaration gives no range",
        ),
        (
            "module leaf(m[0]); input [3:0] m [0:1]; endmodule",
            "the port of the header selects an element of the array `m`: a port reference selects a bit or a part of a vector",
        ),
        (
            "module leaf(a[1'bx]); input [3:0] a; endmodule",
            "the index of a select in a port of the header must be a known 64-bit integer",
        ),
        (
            "module leaf(a[2.5]); input [3:0] a; endmodule",
            "the index of a select in a port of the header must be a known 64-bit integer",
        ),
        (
            "module leaf(a[w]); input [3:0] a; wire w = 1; endmodule",
            "`w` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums",
        ),
        (
            "module leaf(a[S]); input [3:0] a; specparam S = 1; endmodule",
            "`S` is used before its specparam declaration",
        ),
        (
            "module leaf(d[1+:2]); input [3:0] d; endmodule",
            "an indexed part select in the port of the header for `d`: a port reference takes a bit select or a part select",
        ),
        (
            "module leaf(d[2-:2]); input [3:0] d; endmodule",
            "an indexed part select in the port of the header for `d`: a port reference takes a bit select or a part select",
        ),
        (
            "module leaf(m[1][0]); input [3:0] m; endmodule",
            "a second select in the port of the header for `m`: a port reference takes one",
        ),
    ] {
        let found = plain(&format!("{module} module top; reg r; leaf u(r); endmodule\n"));
        let errors = problems(&found, Severity::Error);
        assert!(
            errors.iter().any(|error| error.ends_with(&format!(": {message}"))),
            "{module}: wanted {message:?} in {errors:#?}"
        );
        assert!(found.has_errors(), "{module}");
    }
    // The error stands where the select is written, once for every
    // instance of the definition.
    let found = plain(concat!(
        "module leaf(a[7], m[1][0]);\n",
        "  input [3:0] a, m;\n",
        "endmodule\n",
        "module top; reg r, s; leaf u(r, s), v(r, s); endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        [
            "top.v:1:15: index 7 of the port reference `a` is out of range: 3 to 0".to_owned(),
            "top.v:1:23: a second select in the port of the header for `m`: a port reference takes one".to_owned(),
        ],
        "{errors:#?}"
    );
    // A select the range admits binds its part in each instance: as the
    // range runs, of one bit, and of an atom type, whose range is its bits.
    let found = plain(concat!(
        "module leaf(u[0:1], w[2:1], w[1:1], y[5], z[31], t[63]);\n",
        "  input [0:3] u;\n",
        "  input [3:0] w;\n",
        "  output y, z, t;\n",
        "  integer y, z;\n",
        "  time t;\n",
        "endmodule\n",
        "module top; reg [1:0] r; wire a, b, c; leaf u(r, r, r, a, b, c); endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(
        selects(&found, "top.u"),
        [
            Some("u[0:1]".to_owned()),
            Some("w[2:1]".to_owned()),
            Some("w[1:1]".to_owned()),
            Some("y[5]".to_owned()),
            Some("z[31]".to_owned()),
            Some("t[63]".to_owned()),
        ]
    );
    // A parameter or a localparam of the body gives the index its value as
    // it gives a range bound one. Icarus Verilog 13.0 refuses a name
    // declared after the header, `Unable to bind parameter `P'`.
    let found = plain(concat!(
        "module leaf(a[P], b[L]);\n",
        "  input [3:0] a, b;\n",
        "  parameter P = 1;\n",
        "  localparam L = 2;\n",
        "endmodule\n",
        "module top; reg r, s; leaf u(r, s); endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        selects(&found, "top.u"),
        [Some("a[1]".into()), Some("b[2]".into())]
    );
    // A port nothing gives a direction is reported by the name of its object.
    let found = plain("module leaf(bus[1]); wire [3:0] bus; endmodule");
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        ["top.v:1:33: the port `bus` has no input, output or inout declaration".to_owned()],
        "{errors:#?}"
    );
}

#[test]
fn a_concatenation_in_a_port_of_the_header_binds_its_references() {
    // The verdicts are Icarus Verilog 13.0's on 2026-12-20. It reads a
    // concatenation of references as one port: without a name where the
    // list writes it, `{b[1], c}`, connected by position alone, and by the
    // name of the port where it stands in the parentheses, `.CX({d, e})`.
    // Verilator 5.050 refuses each form with `Unsupported: complex ports`.
    let found = plain(concat!(
        "module leaf({b[1], c}, .CX({d, e}), .OUT({y, z}), .IO({io1, io2}), k);\n",
        "  input [1:0] b, c, d, e;\n",
        "  output reg [1:0] y;\n",
        "  output wire z;\n",
        "  inout wire io1;\n",
        "  inout wire [1:0] io2;\n",
        "  input k;\n",
        "endmodule\n",
        "module top;\n",
        "  reg [3:0] x;\n",
        "  reg [1:0] w;\n",
        "  wire [2:0] out, o;\n",
        "  wire [2:0] IO;\n",
        "  reg [1:0] CX;\n",
        "  reg k;\n",
        "  leaf u(x, w, out, IO, k);\n",
        "  leaf named(.CX(w), .OUT(o), .IO(), .k(k));\n",
        "  leaf star(.OUT(o), .k(k), .*);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let design = &found.design;
    let leaf = design.def(design.instance(instance(&found, "top.u")).def);
    let ports =
        |leaf: &iapyx::design::Def| -> Vec<(String, String, Vec<String>, Option<Direction>)> {
            leaf.ports
                .iter()
                .map(|port| {
                    (
                        port.name.clone(),
                        port.object_name().to_owned(),
                        port.members.clone(),
                        port.direction,
                    )
                })
                .collect()
        };
    // A concatenation port names no one object: `object_name` is empty and
    // `members` names its references in order. A port of the list has no
    // name at all.
    assert_eq!(
        ports(leaf),
        [
            (
                "".to_owned(),
                "".to_owned(),
                ["b", "c"].map(str::to_owned).to_vec(),
                Some(Direction::Input)
            ),
            (
                "CX".to_owned(),
                "".to_owned(),
                ["d", "e"].map(str::to_owned).to_vec(),
                Some(Direction::Input)
            ),
            (
                "OUT".to_owned(),
                "".to_owned(),
                ["y", "z"].map(str::to_owned).to_vec(),
                Some(Direction::Output)
            ),
            (
                "IO".to_owned(),
                "".to_owned(),
                ["io1", "io2"].map(str::to_owned).to_vec(),
                Some(Direction::Inout)
            ),
            (
                "k".to_owned(),
                "k".to_owned(),
                Vec::new(),
                Some(Direction::Input)
            ),
        ]
    );
    for (port, expected) in leaf.ports.iter().zip([
        &["b", "c"][..],
        &["d", "e"],
        &["y", "z"],
        &["io1", "io2"],
        &["k"],
    ]) {
        assert_eq!(port.objects().collect::<Vec<_>>(), expected);
    }
    // Each reference is declared once, with the type and the direction of
    // its declarations.
    assert_eq!(
        names(&found, "top.u"),
        ["b", "c", "d", "e", "y", "z", "io1", "io2", "k"]
    );
    for (name, kind, ty, direction) in [
        (
            "b",
            ObjKind::Net(NetType::Wire),
            "logic [1:0]",
            Direction::Input,
        ),
        (
            "c",
            ObjKind::Net(NetType::Wire),
            "logic [1:0]",
            Direction::Input,
        ),
        (
            "d",
            ObjKind::Net(NetType::Wire),
            "logic [1:0]",
            Direction::Input,
        ),
        (
            "e",
            ObjKind::Net(NetType::Wire),
            "logic [1:0]",
            Direction::Input,
        ),
        ("y", ObjKind::Var, "logic [1:0]", Direction::Output),
        ("z", ObjKind::Net(NetType::Wire), "logic", Direction::Output),
        (
            "io1",
            ObjKind::Net(NetType::Wire),
            "logic",
            Direction::Inout,
        ),
        (
            "io2",
            ObjKind::Net(NetType::Wire),
            "logic [1:0]",
            Direction::Inout,
        ),
        ("k", ObjKind::Net(NetType::Wire), "logic", Direction::Input),
    ] {
        let object = design.object(object(&found, &format!("top.u.{name}")));
        assert_eq!(
            (&object.kind, object.port),
            (&kind, Some(direction)),
            "top.u.{name}"
        );
        assert_eq!(design.r#type(object.ty).to_string(), ty, "top.u.{name}");
    }
    // The concatenation each port binds, as an lvalue in the scope of the
    // instance, each reference whole or the part its select gives.
    let bound = [
        Some("{b[1], c}".to_owned()),
        Some("{d, e}".to_owned()),
        Some("{y, z}".to_owned()),
        Some("{io1, io2}".to_owned()),
        None,
    ];
    for path in ["top.u", "top.named", "top.star"] {
        assert_eq!(selects(&found, path), bound, "{path}");
    }
    let ExprKind::Concat(parts) = &design
        .expr(design.port_select(instance(&found, "top.u"), 1).unwrap())
        .kind
    else {
        panic!("`top.u` port 1 binds no concatenation");
    };
    let refs = parts
        .iter()
        .map(|part| match &design.expr(*part).kind {
            ExprKind::Ref(object) => format!("{object:?}"),
            kind => panic!("{kind:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        refs,
        [object(&found, "top.u.d"), object(&found, "top.u.e")].map(|object| format!("{object:?}"))
    );
    let ExprKind::Select { base, .. } = &design
        .expr(
            match &design
                .expr(design.port_select(instance(&found, "top.u"), 0).unwrap())
                .kind
            {
                ExprKind::Concat(parts) => parts[0],
                kind => panic!("{kind:?}"),
            },
        )
        .kind
    else {
        panic!("the first reference of `top.u` port 0 is no select");
    };
    assert_eq!(
        design.expr(*base).kind,
        ExprKind::Ref(object(&found, "top.u.b"))
    );
    // An instance connects a port of the list by position alone and a port
    // named in the header by that name; `.*` finds the port of the name of
    // the object the parent declares, and nothing for a port with no name.
    assert_eq!(
        connections(&found, "top.u"),
        [
            Some("x".to_owned()),
            Some("w".to_owned()),
            Some("out".to_owned()),
            Some("IO".to_owned()),
            Some("k".to_owned()),
        ]
    );
    assert_eq!(
        connections(&found, "top.named"),
        [
            None,
            Some("w".to_owned()),
            Some("o".to_owned()),
            None,
            Some("k".to_owned()),
        ]
    );
    assert_eq!(
        connections(&found, "top.star"),
        [
            None,
            Some("CX".to_owned()),
            Some("o".to_owned()),
            Some("IO".to_owned()),
            Some("k".to_owned()),
        ]
    );
    // The name of a concatenation port names no object; its references do.
    for external in ["top.u.CX", "top.u.OUT", "top.u.IO"] {
        assert!(design.find(external).is_none(), "{external}");
    }
    for member in ["top.u.b", "top.u.e", "top.u.z", "top.u.io2"] {
        assert!(
            matches!(design.find(member), Some(Found::Object(_))),
            "{member}"
        );
    }
    // A named connection to a port of the list is refused.
    let found = plain(concat!(
        "module leaf({b[1], c}, .CX({d, e}));\n",
        "  input [1:0] b, c, d, e;\n",
        "endmodule\n",
        "module top;\n",
        "  reg [1:0] b, d;\n",
        "  leaf u(.b(b), .CX(d));\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        ["top.v:6:10: the module `leaf` has no port `b`".to_owned()],
        "{errors:#?}"
    );
    // Two concatenation ports may bind one reference, and a reference may
    // be a port of its own beside them.
    let shared = plain(concat!(
        "module leaf({p, q}, {p, r}, p);\n",
        "  input p, q, r;\n",
        "endmodule\n",
        "module top; reg a, b, c; leaf u(a, b, c); endmodule\n",
    ));
    assert!(shared.diagnostics.is_empty(), "{}", shared.render());
    assert_eq!(names(&shared, "top.u"), ["p", "q", "r"]);
    assert_eq!(
        selects(&shared, "top.u"),
        [Some("{p, q}".to_owned()), Some("{p, r}".to_owned()), None]
    );
    // The top-level instance binds its concatenation ports too.
    let root = plain(concat!(
        "module top({a, b}, .CX({c[1]}));\n",
        "  input a, b;\n",
        "  input [1:0] c;\n",
        "endmodule\n"
    ));
    assert!(root.diagnostics.is_empty(), "{}", root.render());
    assert_eq!(
        selects(&root, "top"),
        [Some("{a, b}".to_owned()), Some("{c[1]}".to_owned())]
    );
}

#[test]
fn a_concatenation_in_a_port_of_the_header_reads_the_parameters_of_each_instance() {
    // Icarus Verilog 13.0 reads a select of a reference with the parameters
    // of each instance, as it reads a select of a port (2026-12-20).
    let found = plain(concat!(
        "module leaf #(parameter I = 1)({a[I], b}, .CX({c, d[I+1]}));\n",
        "  input [3:0] a, d;\n",
        "  input b, c;\n",
        "endmodule\n",
        "module top;\n",
        "  reg [3:0] x, y;\n",
        "  reg p, q;\n",
        "  leaf #(2) u(x, y);\n",
        "  leaf v(x, y);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (path, bound) in [
        ("top.u", ["{a[2], b}", "{c, d[3]}"]),
        ("top.v", ["{a[1], b}", "{c, d[2]}"]),
    ] {
        assert_eq!(
            selects(&found, path),
            bound.map(|s| Some(s.to_owned())),
            "{path}"
        );
    }
    // A select a parameter of one instance puts beyond the range is
    // reported in that instance alone, and the port there binds nothing.
    let found = plain(concat!(
        "module leaf #(parameter I = 1)(.CX({a[I], b}));\n",
        "  input [1:0] a;\n",
        "  input b;\n",
        "endmodule\n",
        "module top;\n",
        "  reg [1:0] x, y;\n",
        "  leaf u(x);\n",
        "  leaf #(7) v(y);\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        ["top.v:1:39: index 7 of the port reference `a` is out of range: 1 to 0".to_owned()],
        "{errors:#?}"
    );
    assert_eq!(selects(&found, "top.u"), [Some("{a[1], b}".to_owned())]);
    assert_eq!(selects(&found, "top.v"), [None]);
}

#[test]
fn a_concatenation_in_a_port_of_the_header_is_checked_against_the_declarations_of_its_references() {
    // Icarus Verilog 13.0 refuses a reference nothing declares a direction,
    // `Port c (1) of module leaf has no direction declaration.`, and a
    // member that is not a port reference as a syntax error (2026-12-20).
    // It reads a concatenation whose references differ in direction, each
    // with its own; elaboration reports that port as not elaborated yet,
    // and no reading of the standard was checked against it.
    let undirected = |called: &str, name: &str| {
        format!("the port reference `{name}` of the concatenation port `{called}` has no input, output or inout declaration")
    };
    for (module, message) in [
        (
            "module leaf(.CX({b, c})); input b; endmodule",
            undirected("CX", "c"),
        ),
        (
            "module leaf(.CX({b, c})); input b; wire c; endmodule",
            undirected("CX", "c"),
        ),
        (
            "module leaf({b, c[1]}); input [1:0] b; endmodule",
            undirected("{b, c}", "c"),
        ),
        (
            "module leaf(.CX({b, c})); input [3:0] b; wire b; input c; endmodule",
            "the port `b` has a range in its input declaration and none in its net or variable declaration"
                .to_owned(),
        ),
        (
            "module leaf(.CX({b, c})); input b; reg b; input c; endmodule",
            "the input port `b` is also declared as a variable".to_owned(),
        ),
        (
            "module leaf({b, c}); input b; output b; input c; endmodule",
            "`b` is declared twice as a port".to_owned(),
        ),
        (
            "module leaf(.CX({b, c})); input b, c; endmodule module top; wire w; leaf u(.b(w)); endmodule",
            "the module `leaf` has no port `b`".to_owned(),
        ),
        (
            "module leaf(.CX({b, c})); input b, c; initial $display(\"%b\", CX); endmodule",
            "nothing declares `CX`".to_owned(),
        ),
        (
            "module leaf(.CX({b[5], c})); input [1:0] b; input c; endmodule",
            "index 5 of the port reference `b` is out of range: 1 to 0".to_owned(),
        ),
        (
            "module leaf({b, m[1]}); input b; input [1:0] m [0:1]; endmodule",
            "the port of the header selects an element of the array `m`: a port reference selects a bit or a part of a vector".to_owned(),
        ),
        // A member that is not a port reference is an error where it
        // stands, and the port keeps its slot.
        (
            "module leaf(.CX({b, 1'b0})); input b; endmodule",
            "a port reference must be a simple name with an optional bit or part select".to_owned(),
        ),
        (
            "module leaf(.CX({b, {c, d}})); input b, c, d; endmodule",
            "a port reference must be a simple name with an optional bit or part select".to_owned(),
        ),
        (
            "module leaf({u.b, c}); input c; endmodule",
            "a port reference must be a simple name with an optional bit or part select".to_owned(),
        ),
    ] {
        let found = plain(&format!("{module} module top; reg r; leaf u(r); endmodule\n"));
        let errors = problems(&found, Severity::Error);
        assert!(
            errors
                .iter()
                .any(|error| error.ends_with(&format!(": {message}"))),
            "{module}: wanted {message:?} in {errors:#?}"
        );
        assert!(found.has_errors(), "{module}");
        assert_eq!(
            found
                .design
                .def(found.design.instance(instance(&found, "top.u")).def)
                .ports
                .len(),
            1,
            "{module}"
        );
    }
    // The errors stand where the references are written, each once for
    // every instance of the definition, and the port binds nothing.
    let found = plain(concat!(
        "module leaf(.CX({b, 1'b0}), {c, d[9]});\n",
        "  input b, c;\n",
        "  input [1:0] d;\n",
        "endmodule\n",
        "module top; reg r, s; leaf u(r, s), v(r, s); endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        [
            "top.v:1:21: a port reference must be a simple name with an optional bit or part select".to_owned(),
            "top.v:1:35: index 9 of the port reference `d` is out of range: 1 to 0".to_owned(),
        ],
        "{errors:#?}"
    );
    assert_eq!(selects(&found, "top.u"), [None, None]);
    // A concatenation a reference of which is reported binds nothing.
    let found = plain(concat!(
        "module leaf(.CX({b, c}), .WHOLE(a));\n",
        "  input a;\n",
        "  input b;\n",
        "  wire c;\n",
        "endmodule\n",
        "module top; reg r, s; leaf u(r, s); endmodule\n",
    ));
    assert_eq!(selects(&found, "top.u"), [None, None]);
    assert_eq!(
        connections(&found, "top.u"),
        [Some("r".to_owned()), Some("s".to_owned())]
    );
    // A reference declared with a direction but not a port of the list is
    // reported for what it declares, not for the concatenation.
    let found = plain("module leaf(.CX({b, c})); input b, c, e; endmodule");
    let errors = problems(&found, Severity::Error);
    assert!(
        has(&errors, "`e` is not in the port list of the module"),
        "{errors:#?}"
    );
    assert_eq!(errors.len(), 1, "{errors:#?}");
    // A concatenation whose references differ in direction is reported
    // once with its definition, as a port not elaborated yet, and binds
    // nothing: not as an error of the design.
    for module in [
        "module leaf(.CX({b, c})); input b; output c; endmodule",
        "module leaf({b, c}); output reg [1:0] b; input [1:0] c; endmodule",
    ] {
        let found = plain(&format!(
            "{module} module top; wire [1:0] r, s; leaf u(r), v(s); endmodule\n"
        ));
        assert!(!found.design.is_complete(), "{module}: {}", found.render());
        assert_eq!(
            found.unsupported().collect::<Vec<_>>(),
            [Section::Ports],
            "{module}"
        );
        let called = if module.contains(".CX") {
            "CX"
        } else {
            "{b, c}"
        };
        let unread = problems(&found, Severity::Error);
        assert_eq!(unread.len(), 1, "{module}: {unread:#?}");
        assert!(
            has(
                &unread,
                &format!("the concatenation port `{called}` whose references are declared with different directions")
            ),
            "{module}: {unread:#?}"
        );
        let leaf = found
            .design
            .def(found.design.instance(instance(&found, "top.u")).def);
        assert_eq!(leaf.ports.len(), 1, "{module}");
        assert!(leaf.ports[0].direction.is_none(), "{module}");
        assert_eq!(selects(&found, "top.u"), [None], "{module}");
        assert_eq!(
            connections(&found, "top.u"),
            [Some("r".to_owned())],
            "{module}"
        );
    }
}

#[test]
fn a_concatenation_port_requires_references_and_cannot_itself_be_selected() {
    for (header, body, at, message) in [
        (
            ".C({a,b}[0])",
            "input a,b;",
            "[0]",
            "a select on a concatenation",
        ),
        (".C({})", "", "{}", "at least one port reference"),
        ("{}", "", "{}", "at least one port reference"),
    ] {
        let source = format!("module leaf({header}); {body} endmodule");
        let found = systemverilog(&source);
        let [error] = found.diagnostics.as_slice() else {
            panic!("{source}: {}", found.render());
        };
        assert_eq!(error.code, Code::Port);
        assert!(error.message.contains(message), "{}", found.render());
        let loc = error.loc.unwrap();
        assert_eq!(&source[loc.start as usize..loc.end as usize], at);
        assert_eq!(selects(&found, "leaf"), [None]);
    }
}

#[test]
fn an_unbound_concatenation_port_keeps_its_declared_objects_in_every_instance() {
    for (header, body, message, objects) in [
        (
            ".C({a,b})",
            "input a;",
            "has no input, output or inout declaration",
            vec![("a", Direction::Input)],
        ),
        (
            ".C({a,1'b0,b})",
            "input a,b;",
            "a port reference must be a simple name",
            vec![("a", Direction::Input), ("b", Direction::Input)],
        ),
        (
            ".C({a,b})",
            "input a; output b; assign b=a;",
            "declared with different directions",
            vec![("a", Direction::Input), ("b", Direction::Output)],
        ),
        (
            ".C({a,b})",
            "input a; input a; input b;",
            "`a` is declared twice as a port",
            vec![("a", Direction::Input), ("b", Direction::Input)],
        ),
    ] {
        let source = format!("module leaf({header}); {body} endmodule module top; wire w; leaf u(w), v(w); endmodule");
        let found = plain(&source);
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{source}: {}", found.render());
        };
        assert!(
            diagnostic.message.contains(message),
            "{source}: {}",
            found.render()
        );
        for path in ["top.u", "top.v"] {
            assert_eq!(selects(&found, path), [None], "{source}: {path}");
            assert_eq!(
                names(&found, path),
                objects.iter().map(|(name, _)| *name).collect::<Vec<_>>()
            );
            for (name, direction) in &objects {
                let member = object(&found, &format!("{path}.{name}"));
                assert_eq!(
                    found.design.object(member).port,
                    Some(*direction),
                    "{source}: {path}.{name}"
                );
            }
        }
    }
}

#[test]
fn a_concatenation_port_binds_nothing_after_a_conflicting_or_shadowed_member() {
    for (body, message) in [
        (
            "module leaf(.C({a,b})); input a,b; wire [1:0] a; wire a; endmodule",
            "declared twice",
        ),
        (
            "module leaf #(parameter a=0)(.C({a,b})); input a,b; endmodule",
            "declared twice",
        ),
        (
            "module leaf(.C({a,b})); input wire a; tri a; input b; endmodule",
            "declared as a `wire` net and as a `tri` net",
        ),
        (
            "module leaf(.C({a,b})); input a; reg a; input b; endmodule",
            "also declared as a variable",
        ),
        (
            "module leaf(.C({a,b})); output wire a; reg a; output b; endmodule",
            "also declared as a variable",
        ),
    ] {
        let source = format!("{body} module top; wire [1:0] w; leaf u(w), v(w); endmodule");
        let found = plain(&source);
        assert!(
            found
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(message)),
            "{source}: {}",
            found.render()
        );
        for path in ["top.u", "top.v"] {
            assert_eq!(selects(&found, path), [None], "{source}: {path}");
        }
    }
}

#[test]
fn a_concatenation_port_accepts_split_declarations_but_rejects_an_explicit_kind_twice() {
    for header in [".C({a,b})", "{a,b}"] {
        for (direction, kind) in [("input", "wire"), ("output", "reg")] {
            let source = |body: &str| {
                format!("module leaf({header}); {body} {direction} b; endmodule module top; wire [1:0] w; leaf u(w), v(w); endmodule")
            };
            let split = plain(&source(&format!("{direction} a; {kind} a;")));
            assert!(split.diagnostics.is_empty(), "{}", split.render());
            for path in ["top.u", "top.v"] {
                assert_eq!(selects(&split, path), [Some("{a, b}".to_owned())]);
            }

            for body in [
                format!("{direction} {kind} a; {kind} a;"),
                format!("{kind} a; {direction} {kind} a;"),
            ] {
                let source = source(&body);
                let found = plain(&source);
                let [error] = found.diagnostics.as_slice() else {
                    panic!("{source}: {}", found.render());
                };
                assert_eq!(error.code, Code::Duplicate, "{source}");
                assert_eq!(
                    error.loc.unwrap().start as usize,
                    source.rfind("a;").unwrap()
                );
                for path in ["top.u", "top.v"] {
                    assert_eq!(selects(&found, path), [None], "{source}");
                    assert!(found
                        .design
                        .object(object(&found, &format!("{path}.a")))
                        .port
                        .is_some());
                }
            }
        }
    }
}

#[test]
fn a_concatenation_port_rejects_a_data_typed_direction_with_a_net_declaration() {
    for header in [".C({a,b})", "{a,b}"] {
        for direction in ["input", "inout"] {
            let source = |body: &str| {
                format!("module leaf({header}); {body} {direction} b; endmodule module top; wire [32:0] w; leaf u(w), v(w); endmodule")
            };
            let control = systemverilog(&source(&format!("{direction} int a;")));
            assert!(control.diagnostics.is_empty(), "{}", control.render());
            for path in ["top.u", "top.v"] {
                assert_eq!(selects(&control, path), [Some("{a, b}".to_owned())]);
                let member = control
                    .design
                    .object(object(&control, &format!("{path}.a")));
                assert_eq!(control.design.r#type(member.ty).width(), Some(32));
            }

            for kind in [
                NetType::Wire,
                NetType::Tri,
                NetType::Tri0,
                NetType::Tri1,
                NetType::Wand,
                NetType::Wor,
            ] {
                for body in [
                    format!("{direction} a; {kind} a;"),
                    format!("{kind} a; {direction} a;"),
                ] {
                    let split = systemverilog(&source(&body));
                    assert!(split.diagnostics.is_empty(), "{body}: {}", split.render());
                    for path in ["top.u", "top.v"] {
                        assert_eq!(selects(&split, path), [Some("{a, b}".to_owned())]);
                        let member = split.design.object(object(&split, &format!("{path}.a")));
                        assert_eq!(member.kind, ObjKind::Net(kind));
                        assert_eq!(split.design.r#type(member.ty).width(), Some(1));
                    }
                }

                for (body, first_kind, first_width) in [
                    (format!("{direction} int a; {kind} a;"), NetType::Wire, 32),
                    (format!("{kind} a; {direction} int a;"), kind, 1),
                ] {
                    let source = source(&body);
                    let found = systemverilog(&source);
                    let [error] = found.diagnostics.as_slice() else {
                        panic!("{source}: {}", found.render());
                    };
                    assert_eq!(error.code, Code::Duplicate, "{source}");
                    assert_eq!(
                        error.loc.unwrap().start as usize,
                        source.rfind("a;").unwrap(),
                        "{source}"
                    );
                    for path in ["top.u", "top.v"] {
                        assert_eq!(selects(&found, path), [None], "{source}");
                        let member = found.design.object(object(&found, &format!("{path}.a")));
                        assert_eq!(member.kind, ObjKind::Net(first_kind));
                        assert_eq!(found.design.r#type(member.ty).width(), Some(first_width));
                    }
                }
            }
        }
    }
}

#[test]
fn a_concatenation_port_checks_member_declarations_per_instance() {
    for header in [".C({a,b})", "{a,b}"] {
        let source = format!(
            "module leaf #(parameter W=2)({header}); input [W-1:0] a; wire [1:0] a; input b; endmodule
             module top; wire [2:0] w; leaf u(w); leaf #(4) v(w), v2(w); endmodule"
        );
        let found = plain(&source);
        let [error] = found.diagnostics.as_slice() else {
            panic!("{source}: {}", found.render());
        };
        assert!(
            error
                .message
                .contains("declared as `logic [3:0]` and as `logic [1:0]`"),
            "{}",
            found.render()
        );
        assert_eq!(selects(&found, "top.u"), [Some("{a, b}".to_owned())]);
        for path in ["top.v", "top.v2"] {
            assert_eq!(selects(&found, path), [None]);
            assert_eq!(
                found
                    .design
                    .object(object(&found, &format!("{path}.a")))
                    .port,
                Some(Direction::Input)
            );
        }
    }
}

#[test]
fn a_concatenation_port_reports_every_bad_select_once() {
    let source = "module leaf(.C({a[5],b[6]})); input [1:0] a,b; endmodule module top; wire [3:0] w; leaf u(w); endmodule";
    let found = plain(source);
    let bad = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Code::Port)
        .count();
    assert_eq!(bad, 2, "{}", found.render());
    assert_eq!(selects(&found, "top.u"), [None]);
}

#[test]
fn a_concatenation_in_a_ref_port_of_the_header_is_reported() {
    // As a select in a ref formal is: reported as unsupported, with the
    // connection left unbound (`header_port_selects_on_ref_formals_leave_the_actual_unbound`).
    let found = systemverilog(
        "module leaf({p, q}, .WHOLE(r));\n\
         ref logic [1:0] p, q, r;\n\
         endmodule\n\
         module top; logic [1:0] a, b; leaf u(a, b); endmodule",
    );
    assert_eq!(
        found.unsupported().collect::<Vec<_>>(),
        [Section::Ports],
        "{}",
        found.render()
    );
    assert_eq!(found.diagnostics.len(), 1, "{}", found.render());
    assert_eq!(connections(&found, "top.u"), [None, Some("b".into())]);
    assert_eq!(selects(&found, "top.u"), [None, None]);
    assert_eq!(
        found.design.variable_storage(object(&found, "top.u.r")),
        Some(object(&found, "top.b"))
    );
    // A reference of the concatenation nothing declares a direction is
    // reported as one of any concatenation port is, and the port then
    // binds nothing, with no further report.
    let found = systemverilog(
        "module leaf({p, q});\nref logic [1:0] p;\nendmodule\nmodule top; logic [1:0] a; leaf u(a); endmodule",
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        ["top.sv:1:17: the port reference `q` of the concatenation port `{p, q}` has no input, output or inout declaration".to_owned()],
        "{errors:#?}"
    );
    assert_eq!(connections(&found, "top.u"), [Some("a".to_owned())]);
}

/// A header of port declarations takes, where a port stands, a name that
/// inherits the declaration before it, the `b` of `input a, b`, and nothing
/// else (IEEE 1800-2017 §23.2.2, A.2.1.2). A concatenation, a select and
/// `.EXT(sig)` are ports of a header of names (IEEE 1364-2005 §12.3.2);
/// written in a header of declarations, each is reported where it stands
/// and the design is incomplete, where it used to be dropped without a
/// report. Icarus Verilog 13.0 refuses each with a syntax error and
/// Verilator 5.054 reads a concatenation alone, which
/// `elaboration-coverage.md` records:
/// `tests/elaboration_differential.rs::a_concatenation_in_a_header_of_port_declarations_is_reported_as_icarus_refuses_it`.
#[test]
fn a_port_that_is_not_a_name_in_a_header_of_port_declarations_is_reported() {
    let cited = "(IEEE 1364-2005 §12.3; IEEE 1800 clause 23) is not elaborated yet";
    let ports = |found: &Elaborated, path: &str| -> Vec<(String, Option<Direction>)> {
        let def = found.design.instance(instance(found, path)).def;
        found
            .design
            .def(def)
            .ports
            .iter()
            .map(|port| (port.name.clone(), port.direction))
            .collect()
    };
    let both = |header: &str, body: &str| {
        let source = format!("module m({header});\n{body}endmodule\n");
        [
            (plain(&source), "top.v"),
            (systemverilog(&source), "top.sv"),
        ]
    };
    // A concatenation, before or after a declaration.
    for (header, at) in [
        ("input a, {b, c}", 19),
        ("{b, c}, input a", 10),
        ("input a, {b}", 19),
    ] {
        for (found, file) in both(header, "") {
            assert_eq!(
                lines(&found),
                [format!(
                    "{file}:1:{at}: error: a concatenated port expression {cited}"
                )],
                "{header}"
            );
            assert!(!found.design.is_complete(), "{header}");
        }
    }
    // A select before the first declaration is reported at the port, which
    // keeps its name.
    for (found, file) in both("bus[1], input a", "") {
        assert_eq!(
            lines(&found),
            [format!(
                "{file}:1:10: error: a bit or part select in a port of the header {cited}"
            )]
        );
        assert!(!found.design.is_complete());
        assert_eq!(
            ports(&found, "m")
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["bus", "a"]
        );
    }
    // After a declaration, `bus[1]` is no select in IEEE 1800: the
    // dimension declares an array port (IEEE 1800 §23.2.2, §7.4.2), which
    // both references read.
    let found = systemverilog("module m(input a, bus[1]);\nendmodule\n");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let bus = found.design.object(object(&found, "m.bus"));
    assert_eq!(found.design.r#type(bus.ty).unpacked, [Dim::new(0, 0)]);
    // `.EXT(sig)` before the first declaration is reported where it stands
    // and keeps its name.
    for (found, file) in both(".EXT(sig), input b", "input sig;\n") {
        assert_eq!(
            lines(&found),
            [
                format!(
                    "{file}:1:10: error: the port `.EXT( ... )` with a name apart from its \
                     object {cited}"
                ),
                format!(
                    "{file}:1:10: error: the port `EXT` has no input, output or inout declaration"
                ),
                format!("{file}:2:7: error: `sig` is not in the port list of the module"),
            ],
            "{file}"
        );
        assert!(!found.design.is_complete(), "{file}");
        assert_eq!(
            ports(&found, "m"),
            [
                ("EXT".to_owned(), None),
                ("b".to_owned(), Some(Direction::Input))
            ]
        );
    }
    // An explicit port of a direction after it (IEEE 1800 §23.2.2.2) is
    // another construct; the leading port is reported all the same.
    let found = systemverilog(concat!(
        "module leaf(.EXT(sig), input .OUT(x));\n",
        "input sig;\n",
        "endmodule\n"
    ));
    let report = format!(
        "top.sv:1:13: error: the port `.EXT( ... )` with a name apart from its object {cited}"
    );
    assert!(lines(&found).contains(&report), "{}", found.render());
    assert!(!found.design.is_complete());
    assert_eq!(ports(&found, "leaf")[0].0, "EXT");
    // What the parentheses hold changes nothing.
    for (header, at, name) in [
        ("input a, .EXT(sig)", 19, "EXT"),
        (".EXT(bus[1]), input a", 10, "EXT"),
        ("input a, .E()", 19, "E"),
        ("input a, .E({a, b})", 19, "E"),
        ("input a, .E(x.y)", 19, "E"),
    ] {
        for (found, file) in both(header, "") {
            let report = format!(
                "{file}:1:{at}: error: the port `.{name}( ... )` with a name apart from its \
                 object {cited}"
            );
            assert!(
                lines(&found).contains(&report),
                "{header}: {}",
                found.render()
            );
            assert!(!found.design.is_complete(), "{header}");
        }
    }
    // Another expression where a name stands is reported too.
    for header in ["x.y, input b", "f(x), input b"] {
        for (found, file) in both(header, "") {
            let report = format!(
                "{file}:1:10: error: a port expression in a header of port declarations {cited}"
            );
            assert!(
                lines(&found).contains(&report),
                "{header}: {}",
                found.render()
            );
            assert!(!found.design.is_complete(), "{header}");
        }
    }
    // An empty slot is the parser's report alone.
    let found = systemverilog("module m(, input a);\nendmodule\n");
    assert_eq!(
        lines(&found),
        ["top.sv:1:10: error: an empty port is only allowed in a non-ANSI header".to_owned()]
    );
    // A name that inherits the declaration before it is unchanged.
    for (found, _) in both("input a, b", "") {
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{}", found.render());
        assert_eq!(
            ports(&found, "m"),
            [
                ("a".to_owned(), Some(Direction::Input)),
                ("b".to_owned(), Some(Direction::Input))
            ]
        );
    }
}

#[test]
fn an_escaped_reference_keeps_the_space_that_ends_it() {
    let found = plain(
        "module m; reg [1:0] \\a.b ; initial begin $display(\"%b\", \\a.b [1]); \\a.b [0] = 1; end endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let (_, body) = procedural(&found, "m", 0);
    let text = found.design.stmt_text(body);
    assert!(text.contains("\\a.b [1]"), "{text}");
    let again = plain(&format!(
        "module m; reg [1:0] \\a.b ; initial {text} endmodule"
    ));
    assert!(again.diagnostics.is_empty(), "{}", again.render());
}

#[test]
fn scope_arguments_to_system_tasks_are_reported_as_unread_names() {
    let found = plain(concat!(
        "module child; reg s; endmodule\n",
        "module top; reg s;\n",
        "  initial begin\n",
        "    $dumpvars(0, top);\n",
        "    $dumpvars(1, u);\n",
        "    $dumpvars(0, u.s);\n",
        "    $dumpvars(0, s);\n",
        "  end\n",
        "  child u();\n",
        "endmodule\n",
    ));
    assert!(!found.design.is_complete());
    assert_eq!(found.diagnostics.len(), 3, "{}", found.render());
    for (diagnostic, (name, position)) in found.diagnostics.iter().zip([
        ("top", "top.v:4:18"),
        ("u", "top.v:5:18"),
        ("u.s", "top.v:6:18"),
    ]) {
        assert_eq!(diagnostic.code, Code::Unsupported);
        assert_eq!(diagnostic.section, Some(Section::Names));
        let loc = diagnostic.loc.unwrap();
        assert!(found.design.unread().contains(&loc));
        assert_eq!(found.design.sources().text(loc), Some(name));
        assert_eq!(found.design.position(loc).unwrap().to_string(), position);
    }
    let (_, block) = procedural(&found, "top", 0);
    let calls = stmt(&found, block).children();
    assert_eq!(found.design.stmt_text(calls[3]), "$dumpvars(0, s);");

    let unknown = plain("module top; initial $dumpvars(0, missing); endmodule");
    assert_eq!(unknown.diagnostics.len(), 1, "{}", unknown.render());
    assert_eq!(unknown.diagnostics[0].code, Code::Undeclared);
}

#[test]
fn disable_of_an_escaped_block_name_round_trips() {
    let source = r"reg \x.y ; initial begin : \b.k \x.y = 1; disable \b.k ; end";
    let found = plain(&format!("module m; {source} endmodule"));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let (_, body) = procedural(&found, "m", 0);
    let text = found.design.stmt_text(body);
    assert!(text.contains(r"disable \b.k ;"), "{text}");

    let again = plain(&format!(r"module m; reg \x.y ; initial {text} endmodule"));
    assert!(again.diagnostics.is_empty(), "{}", again.render());
    let (_, body) = procedural(&again, "m", 0);
    let statements = stmt(&again, body).children();
    assert_eq!(
        stmt(&again, statements[1]).kind,
        StmtKind::Disable {
            name: r"\b.k".to_owned(),
            target: Some(body),
        }
    );
}

/// A `vectored` or `scalared` declaration preserves the net's type, range
/// and access modifier (IEEE 1364-2005 §4.3.2 and IEEE 1800-2023 §6.9.2).
/// A one-bit range such as `[0:0]` satisfies the packed dimension requirement.
#[test]
fn vectored_and_scalared_nets_are_declared_with_their_vector_kind() {
    let found = plain(concat!(
        "module m;\n",
        "  wire vectored [3:0] v1;\n",
        "  wire scalared [3:0] v2;\n",
        "  wire [3:0] plain_net;\n",
        "  wire vectored [0:0] v3;\n",
        "  trireg (small) scalared [1:0] #1 v4;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(names(&found, "m"), ["v1", "v2", "plain_net", "v3", "v4"]);
    let vector = |name: &str| {
        found
            .design
            .object(object(&found, &format!("m.{name}")))
            .net
            .as_ref()
            .and_then(|props| props.vector)
    };
    assert_eq!(vector("v1"), Some(VectorKind::Vectored));
    assert_eq!(vector("v2"), Some(VectorKind::Scalared));
    assert_eq!(vector("v3"), Some(VectorKind::Vectored));
    assert_eq!(vector("v4"), Some(VectorKind::Scalared));
    assert_eq!(vector("plain_net"), None);
    for (name, width) in [("v1", 4), ("v2", 4), ("v3", 1), ("v4", 2)] {
        let ty = found
            .design
            .r#type(found.design.object(object(&found, &format!("m.{name}"))).ty);
        assert_eq!(ty.width(), Some(width), "{name}");
    }
    let v4 = found
        .design
        .object(object(&found, "m.v4"))
        .net
        .clone()
        .unwrap();
    assert_eq!(v4.charge, Some(iapyx::design::Charge::Small));
    assert!(v4.delay.is_some());
    assert!(matches!(
        found.design.object(object(&found, "m.v4")).kind,
        ObjKind::Net(NetType::Trireg)
    ));
}

/// `vectored` and `scalared` stand only in a declaration with a range
/// (IEEE 1364-2005 §4.2.1, Syntax 4-1; IEEE 1800-2023 §6.7, Syntax 6-2
/// note 16): a net without one is reported at the keyword, and the net is
/// still declared.
#[test]
fn a_vectored_or_scalared_net_with_no_range_is_refused_at_the_keyword() {
    let found = plain(concat!(
        "module m;\n",
        "  wire vectored v;\n",
        "  wire scalared s;\n",
        "  wire vectored [0:0] ok;\n",
        "endmodule\n",
    ));
    let reported = problems(&found, Severity::Error);
    assert_eq!(
        reported,
        [
            "top.v:2:8: `vectored` needs a range: a net declared `vectored` has at least one packed dimension (IEEE 1364-2005 §4.2.1; IEEE 1800-2023 §6.7)",
            "top.v:3:8: `scalared` needs a range: a net declared `scalared` has at least one packed dimension (IEEE 1364-2005 §4.2.1; IEEE 1800-2023 §6.7)",
        ]
    );
    assert_eq!(names(&found, "m"), ["v", "s", "ok"]);
}

#[test]
fn a_typed_vectored_or_scalared_net_requires_a_packed_dimension() {
    let found = systemverilog(concat!(
        "module top #(parameter type T = logic, parameter type Word = logic [3:0]);\n",
        "  wire vectored logic v;\n",
        "  wire scalared bit s;\n",
        "  wire vectored T t;\n",
        "  wire vectored logic [0:0] one;\n",
        "  wire vectored Word word_net;\n",
        "endmodule\n",
    ));
    let expected = [(2, "vectored"), (3, "scalared"), (4, "vectored")].map(|(line, keyword)| {
        format!(
            "top.sv:{line}:8: `{keyword}` needs a range: a net declared `{keyword}` has at least one \
             packed dimension (IEEE 1364-2005 §4.2.1; IEEE 1800-2023 §6.7)"
        )
    });
    assert_eq!(problems(&found, Severity::Error), expected);
    for (name, range) in [("one", Dim::new(0, 0)), ("word_net", Dim::new(3, 0))] {
        let net = found.design.object(object(&found, &format!("top.{name}")));
        assert_eq!(found.design.r#type(net.ty).packed, [range]);
    }
}

/// A select of an unpacked array of `vectored` nets reads a whole word
/// before the packed dimension; only a select of the word is refused, once,
/// at the first packed select.
#[test]
fn a_select_of_an_array_of_vectored_nets_is_refused_only_past_the_unpacked_dimensions() {
    let found = plain(concat!(
        "module m;\n",
        "  wire vectored [3:0] words [0:1];\n",
        "  wire [3:0] a = words[0];\n",
        "  wire b = words[1][2];\n",
        "  wire c = words[1][2][0];\n",
        "endmodule\n",
    ));
    let rule = "is declared `vectored`: iapyx does not read a bit or part select of it (an implementation choice, IEEE 1364-2005 §4.3.2; IEEE 1800-2023 §6.9.2)";
    let reported = problems(&found, Severity::Error);
    assert_eq!(
        reported,
        [
            format!("top.v:4:20: `words` {rule}"),
            format!("top.v:5:20: `words` {rule}"),
        ]
    );
}

/// A select of a port of a non-ANSI header that names a `vectored` net is
/// refused as a select in an expression is, and the port binds nothing.
#[test]
fn a_select_in_a_port_of_the_header_of_a_vectored_net_is_refused() {
    let found = plain(concat!(
        "module leaf(v[1], .SEL(v[2:1]), y);\n",
        "  wire vectored [3:0] v;\n",
        "  output y;\n",
        "endmodule\n",
    ));
    let rule = "is declared `vectored`: iapyx does not read a bit or part select of it (an implementation choice, IEEE 1364-2005 §4.3.2; IEEE 1800-2023 §6.9.2)";
    let reported: Vec<String> = problems(&found, Severity::Error)
        .into_iter()
        .filter(|problem| problem.ends_with(rule))
        .collect();
    assert_eq!(
        reported,
        [
            format!("top.v:1:14: `v` {rule}"),
            format!("top.v:1:25: `v` {rule}"),
        ]
    );
    assert_eq!(selects(&found, "leaf"), [None, None, None]);
}

/// iapyx chooses to reject packed selects of a `vectored` net, as permitted
/// by IEEE 1364-2005 §4.3.2 and IEEE 1800-2023 §6.9.2. Packed selects of
/// `scalared` nets and nets with no modifier are accepted.
/// The select is reported once at each place it is written, in a continuous
/// assignment, a gate terminal, a port connection and a process statement,
/// and the expression keeps it.
#[test]
fn a_select_of_a_vectored_net_is_an_error_at_the_select() {
    let found = plain(concat!(
        "module leaf(input [1:0] a, output y); assign y = ^a; endmodule\n",
        "module top(input [3:0] a, output [1:0] q, output r, output [3:0] s, output [1:0] t);\n",
        "  wire vectored [3:0] v;\n",
        "  wire scalared [3:0] c;\n",
        "  wire [3:0] p;\n",
        "  assign v = a;\n",
        "  assign c = a;\n",
        "  assign p = a;\n",
        "  assign q = v[1:0];\n",
        "  assign r = c[2] ^ p[1] ^ v[3];\n",
        "  buf g1 (s[3], v[2]);\n",
        "  leaf u(.a(v[1:0]), .y(t[0]));\n",
        "  initial t[1] = v[1:0][1];\n",
        "endmodule\n",
    ));
    let rule = "is declared `vectored`: iapyx does not read a bit or part select of it (an implementation choice, IEEE 1364-2005 §4.3.2; IEEE 1800-2023 §6.9.2)";
    let reported = problems(&found, Severity::Error);
    assert_eq!(
        reported,
        [
            format!("top.v:9:15: `v` {rule}"),
            format!("top.v:10:29: `v` {rule}"),
            format!("top.v:11:18: `v` {rule}"),
            format!("top.v:12:14: `v` {rule}"),
            format!("top.v:13:19: `v` {rule}"),
        ]
    );
    assert!(found
        .diagnostics
        .iter()
        .all(|diagnostic| diagnostic.code == Code::Syntax));
    assert!(found.unsupported().next().is_none(), "{}", found.render());
    assert_eq!(connected(&found, "top.u"), ["v[1:0]", "t[0]"]);
    let kept: Vec<String> = assigns(&found, "top")
        .iter()
        .map(|(lhs, rhs)| {
            format!(
                "{} = {}",
                found.design.expr_text(*lhs),
                found.design.expr_text(*rhs)
            )
        })
        .collect();
    assert_eq!(
        kept,
        [
            "v = a",
            "c = a",
            "p = a",
            "q = v[1:0]",
            "r = c[2] ^ p[1] ^ v[3]",
        ]
    );
}

#[test]
fn escaped_string_bytes_reach_integer_and_real_parameters() {
    let found = systemverilog(
        r#"module top;
  localparam [15:0] P = "\377";
  localparam real R = "\x80A";
  localparam string S = "\377";
  localparam [15:0] Q = S;
  localparam string B = 8'hff;
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("top.P", Const::int(255, 16, false)),
        ("top.R", Const::Real(f64::from(0x8041))),
        ("top.S", Const::Str(vec![255])),
        ("top.Q", Const::int(255, 16, false)),
        ("top.B", Const::Str(vec![255])),
    ] {
        let ObjKind::Param { value, .. } = &found.design.object(object(&found, name)).kind else {
            panic!("{name} is not a parameter");
        };
        assert_eq!(value.as_ref(), Some(&expected), "{name}");
    }
}

/// A string wider than the integer parameter it is given to keeps its low
/// bytes: the bytes the width cannot hold are dropped at the left, a width
/// that is not a multiple of eight keeps the low bits of the byte it cuts,
/// and the parameter reads the bits with its own signing (IEEE 1364-2005
/// §2.6.1; IEEE 1800-2017 §5.9). The bits are what Icarus Verilog 13.0
/// and Verilator 5.050 print with `%h` for the same string literal in a
/// parameter of the same width.
#[test]
fn a_string_keeps_its_low_bytes_in_an_integer_parameter() {
    let found = systemverilog(
        r#"module top;
  localparam string S = "abcd";
  localparam [7:0] B = S;
  localparam [15:0] W = S;
  localparam [11:0] N = "ab";
  localparam [31:0] L = S;
  localparam [63:0] X = S;
  localparam byte Y = S;
  localparam [0:0] Z = "ab";
  localparam [23:0] T = S;
  localparam [127:0] H = "abcdefghijklmnop";
  localparam [129:0] V = "abcdefghijklmnopq";
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected, signed) in [
        ("top.B", Vec4::from_u64(8, 0x64), false),
        ("top.W", Vec4::from_u64(16, 0x6364), false),
        ("top.N", Vec4::from_u64(12, 0x162), false),
        ("top.L", Vec4::from_u128(32, 0x61626364), false),
        ("top.X", Vec4::from_u128(64, 0x61626364), false),
        ("top.Y", Vec4::from_u64(8, 0x64), true),
        ("top.Z", Vec4::from_u64(1, 0), false),
        ("top.T", Vec4::from_u64(24, 0x626364), false),
        (
            "top.H",
            Vec4::from_u128(128, 0x6162636465666768696a6b6c6d6e6f70),
            false,
        ),
        (
            "top.V",
            Vec4::from_value(130, &[0x6a6b6c6d6e6f7071, 0x6263646566676869, 0x1]),
            false,
        ),
    ] {
        let ObjKind::Param { value, .. } = &found.design.object(object(&found, name)).kind else {
            panic!("{name} is not a parameter");
        };
        assert_eq!(
            value.as_ref(),
            Some(&Const::Int {
                value: expected,
                signed
            }),
            "{name}"
        );
    }
}

/// A string literal given whole to `$bits` or `$clog2` is the unsigned
/// constant it stands for, eight bits a character (IEEE 1364-2005 §2.6.1,
/// §17.11; IEEE 1800-2017 §5.9, §20.6.2): `$bits` gives its width and
/// `$clog2` the logarithm of its value.
#[test]
fn a_string_literal_given_to_bits_or_clog2_is_read_as_an_unsigned_constant() {
    // The value of a parameter of `top`: `None` when elaboration left it
    // unread.
    let parameter = |found: &Elaborated, name: &str| {
        let ObjKind::Param { value, .. } = &found
            .design
            .object(object(found, &format!("top.{name}")))
            .kind
        else {
            panic!("top.{name} is not a parameter");
        };
        value.clone()
    };
    let found = systemverilog(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  localparam W = $bits(\"A\"), C = $clog2(\"A\");\n",
        "  localparam WIDE = $bits(\"AB\"), LOG = $clog2(\"AB\");\n",
        "  if (W == 8 && C == 7 && WIDE == 16 && LOG == 15)\n",
        "    begin : expected leaf u(); end\n",
        "  else begin : unexpected leaf v(); end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [("W", 8), ("C", 7), ("WIDE", 16), ("LOG", 15)] {
        assert_eq!(
            parameter(&found, name),
            Some(Const::int(expected, 32, true)),
            "top.{name}"
        );
    }
    instance(&found, "top.expected.u");
    assert!(
        found.design.find("top.unexpected").is_none(),
        "{}",
        found.render()
    );

    let found = plain("module top; localparam C = $clog2(\"AB\"); endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(parameter(&found, "C"), Some(Const::int(15, 32, true)));
}

/// A lone token that is not a string literal, such as `null`, given to
/// `$bits` is reported by the typing layer where it stands, at the token,
/// not left unread without a word.
#[test]
fn a_lone_keyword_token_given_to_bits_is_reported() {
    let found = systemverilog("module top; localparam N = $bits(null); endmodule");
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:1:34: `null` (IEEE 1364-2005 §5.4; IEEE 1800 clause 11) is not elaborated \
          yet"
        ]
    );
}

/// The value of a parameter of `top`: `None` when elaboration left it
/// unread.
fn top_parameter(found: &Elaborated, name: &str) -> Option<Const> {
    let ObjKind::Param { value, .. } = &found
        .design
        .object(object(found, &format!("top.{name}")))
        .kind
    else {
        panic!("top.{name} is not a parameter");
    };
    value.clone()
}

#[test]
fn bit_vector_queries_require_systemverilog() {
    for (name, expected, width, signed) in [
        ("$countones", 2, 32, true),
        ("$onehot", 0, 1, false),
        ("$onehot0", 0, 1, false),
        ("$isunknown", 0, 1, false),
    ] {
        let text = format!("module top; localparam Q = {name}(3); endmodule");
        let verilog = plain(&text);
        let [diagnostic] = verilog.diagnostics.as_slice() else {
            panic!("{name}: {}", verilog.render());
        };
        assert_eq!(diagnostic.code, Code::Parameter);
        assert!(diagnostic.message.contains("requires SystemVerilog"));
        assert_eq!(
            verilog.design.sources().text(diagnostic.loc.unwrap()),
            Some(name)
        );

        let sv = systemverilog(&text);
        assert!(sv.diagnostics.is_empty(), "{}", sv.render());
        assert_eq!(
            top_parameter(&sv, "Q"),
            Some(Const::int(expected, width, signed)),
            "{name}"
        );
    }
}

/// The result of `$countbits` is an `int`: 32 bits, signed (IEEE 1800-2017
/// §20.9), read where a constant is: a range bound, a generate condition
/// and an instance's local parameter under an override and a defparam.
#[test]
fn countbits_is_an_int_read_in_a_range_a_condition_and_an_override() {
    let found = systemverilog(
        r#"module leaf #(parameter [7:0] V = 0);
  localparam N = $countbits(V, '1, 'x);
  if ($countbits(V, 'z)) begin : unknown initial $display("%m"); end
endmodule
module top;
  localparam [7:0] U = 8'b1xz0_1010;
  localparam N = $countbits(U, '1), WIDE = $countbits({U, U}, '0, 'x);
  wire [$countbits(U, '1)-1:0] w;
  wire [$countbits(U, '1, 'x)-1:0] x;
  if ($countbits(U, 'x, 'z) == 2) begin : two_unknown leaf u(); end
  leaf a();
  leaf #({7'b0, 1'bz}) z();
  defparam a.V = {8{1'b1}};
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, value) in [("N", 3), ("WIDE", 8)] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(value, 32, true)),
            "top.{name}"
        );
    }
    let ty = |path: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, path)).ty)
    };
    assert_eq!(ty("top.w").packed, [Dim::new(2, 0)]);
    assert_eq!(ty("top.x").packed, [Dim::new(3, 0)]);
    instance(&found, "top.two_unknown.u");
    let leaf = |path: &str| match &found.design.object(object(&found, path)).kind {
        ObjKind::Param { value, .. } => value.clone(),
        _ => panic!("{path} is not a parameter"),
    };
    assert_eq!(leaf("top.a.N"), Some(Const::int(8, 32, true)), "eight ones");
    assert!(found.design.find("top.a.unknown").is_none());
    assert_eq!(
        leaf("top.z.N"),
        Some(Const::int(0, 32, true)),
        "a `z` is neither a one nor an `x`"
    );
    assert!(found.design.find("top.a.unknown").is_none());
    assert!(matches!(
        found.design.find("top.z.unknown"),
        Some(Found::Scope(_))
    ));
}

/// `$countbits` is a system function of IEEE 1800 (§20.9), and its
/// arguments that are not a bit-stream value or a control bit are an error
/// of the design at the argument.
#[test]
fn countbits_requires_systemverilog() {
    let text = "module top; localparam Q = $countbits(3, 1'b1); endmodule";
    let verilog = plain(text);
    let [diagnostic] = verilog.diagnostics.as_slice() else {
        panic!("{}", verilog.render());
    };
    assert_eq!(diagnostic.code, Code::Parameter);
    assert!(diagnostic.message.contains("requires SystemVerilog"));
    assert_eq!(
        verilog.design.sources().text(diagnostic.loc.unwrap()),
        Some("$countbits")
    );

    let sv = systemverilog(text);
    assert!(sv.diagnostics.is_empty(), "{}", sv.render());
    assert_eq!(top_parameter(&sv, "Q"), Some(Const::int(2, 32, true)));
}

/// A constant function reads `$countbits` with the arguments of the call
/// (IEEE 1800-2017 §13.4, §20.9), and reports a call of it without a
/// control bit where the call stands.
#[test]
fn countbits_runs_inside_a_constant_function() {
    let found = systemverilog(
        r#"module top;
  localparam [7:0] V = 8'b1111_1000;
  function automatic int matching(input [7:0] v, input bit level);
    return $countbits(v, level, 'x);
  endfunction
  localparam ONES = matching(V, 1'b1), ZEROS = matching(V, 1'b0);
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "ONES"), Some(Const::int(5, 32, true)));
    assert_eq!(
        top_parameter(&found, "ZEROS"),
        Some(Const::int(3, 32, true))
    );

    let found = systemverilog(
        r#"module top;
  function automatic int bad(input [7:0] v);
    return $countbits(v);
  endfunction
  localparam B = bad(8'd5);
endmodule"#,
    );
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert!(
        diagnostic
            .message
            .contains("`$countbits` takes a value and one or more control bits"),
        "{}",
        found.render()
    );
    assert_eq!(
        found.design.sources().text(diagnostic.loc.unwrap()),
        Some("$countbits(v)")
    );
}

/// System function names are case-sensitive (IEEE 1800-2017 §5.6.3): a
/// constant system function is matched as written, in every family, inside a
/// constant function and directly in a constant expression, and a name in
/// another case or with extra dollar signs is rejected at the call, where
/// the statement runs, where it does not, and where only the return type of
/// the call is read.
#[test]
fn constant_system_functions_match_the_name_as_written() {
    for (call, written, meant) in [
        ("$COUNTONES(v)", "$COUNTONES", "$countones"),
        ("$BITS(v)", "$BITS", "$bits"),
        ("$CLOG2(8)", "$CLOG2", "$clog2"),
        ("$SIZE(v)", "$SIZE", "$size"),
        ("$RTOI(1.2)", "$RTOI", "$rtoi"),
        ("$SIGNED(v)", "$SIGNED", "$signed"),
        ("$LN(1)", "$LN", "$ln"),
        ("$$clog2(8)", "$$clog2", "$clog2"),
        ("$$bits(1)", "$$bits", "$bits"),
        ("$$signed(8)", "$$signed", "$signed"),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  localparam [7:0] V = 8'h42;\n  function automatic int f(input [7:0] v);\n    return {call};\n  endfunction\n  localparam P = f(V);\nendmodule"
        ));
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{call}: {}", found.render())
        };
        assert_eq!(
            diagnostic.code,
            Code::Parameter,
            "{call}: {}",
            found.render()
        );
        assert_eq!(
            diagnostic.message,
            format!("`{written}` is not a system function; did you mean `{meant}`?"),
            "{call}: {}",
            found.render()
        );
        assert_eq!(
            found.design.sources().text(diagnostic.loc.unwrap()),
            Some(call),
            "{call}"
        );

        // The same words where the statement is not run, and where only the
        // return type is read: a call checks every statement of each body it
        // references for its names, including inside a type query.
        let expected = format!("`{written}` is not a system function; did you mean `{meant}`?");
        for body in [call.to_owned(), format!("$bits({call})")] {
            for (statement, expression) in [
                (format!("if (0) return {body}; return 0;"), "f(V)"),
                (format!("return {body};"), "1 ? 42 : f(V)"),
                (format!("return {body};"), "0 ? f(V) : 42"),
                (format!("if (0) return {body}; return 0;"), "1 ? 42 : f(V)"),
            ] {
                let found = systemverilog(&format!(
                    "module top;
                       localparam [7:0] V = 8'h42;
                       function automatic int f(input [7:0] v); {statement} endfunction
                       localparam P = {expression};
                     endmodule"
                ));
                assert!(
                    problems(&found, Severity::Error)
                        .iter()
                        .any(|error| error.contains(&expected)),
                    "{statement}, {expression}: {}",
                    found.render()
                );
            }
        }

        // Directly in a constant expression the operand is the module's `V`.
        let direct = call.replace("(v)", "(V)");
        let found = systemverilog(&format!(
            "module top;\n  localparam [7:0] V = 8'h42;\n  localparam P = {direct};\nendmodule"
        ));
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{direct}: {}", found.render())
        };
        assert_eq!(diagnostic.severity, Severity::Error, "{direct}");
        assert!(
            diagnostic.message.contains(&format!("`{written}`")),
            "{direct}: {}",
            found.render()
        );
        assert_eq!(
            found.design.sources().text(diagnostic.loc.unwrap()),
            Some(direct.as_str()),
            "{direct}"
        );
    }

    let found = systemverilog(
        r#"module top;
  localparam [7:0] V = 8'h42;
  function automatic int q_countones(input [7:0] v);
    return $countones(v);
  endfunction
  function automatic int q_bits(input [7:0] v);
    return $bits(v);
  endfunction
  function automatic int q_clog2();
    return $clog2(8);
  endfunction
  function automatic int q_size(input [7:0] v);
    return $size(v);
  endfunction
  function automatic int q_rtoi();
    return $rtoi(1.2);
  endfunction
  function automatic int q_signed(input [7:0] v);
    return $signed(v);
  endfunction
  function automatic int q_ln();
    return $ln(1);
  endfunction
  localparam A = q_countones(V), B = q_bits(V), C = q_clog2(), D = q_size(V), E = q_rtoi(), F = q_signed(V), G = q_ln();
  localparam H = $countones(V), I = $bits(V), J = $clog2(8);
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, value) in [
        ("A", 2),
        ("B", 8),
        ("C", 3),
        ("D", 8),
        ("E", 1),
        ("F", 66),
        ("G", 0),
        ("H", 2),
        ("I", 8),
        ("J", 3),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(value, 32, true)),
            "top.{name}"
        );
    }
}

/// A string or an array of strings in a process expression is reported as
/// unsupported at the operand. An integral operand, a string literal and a
/// character of a string are still read (IEEE 1800-2017 §20.9, §5.9, §6.16).
#[test]
fn bit_queries_report_string_operands_as_unsupported_in_process_expressions() {
    for (call, name) in [
        ("$countbits(S, '1)", "countbits"),
        ("$countones(S)", "countones"),
        ("$onehot(S)", "onehot"),
        ("$onehot0(S)", "onehot0"),
        ("$isunknown(S)", "isunknown"),
    ] {
        let expected = format!("a dynamically sized bit-stream operand of `${name}`");
        for source in [
            format!(
                "module top;\n  localparam string S = \"ab\";\n  logic y;\n  assign y = {call};\nendmodule"
            ),
            format!(
                "module top;\n  localparam string S = \"ab\";\n  int y = {call};\nendmodule"
            ),
        ] {
            let found = systemverilog(&source);
            let [diagnostic] = found.diagnostics.as_slice() else {
                panic!("{call}: {}", found.render());
            };
            assert_eq!(
                diagnostic.code,
                Code::Unsupported,
                "{call}: {}",
                found.render()
            );
            assert_eq!(
                diagnostic.section,
                Some(Section::Typing),
                "{call}: {}",
                found.render()
            );
            assert!(
                diagnostic.message.starts_with(&expected),
                "{call}: {}",
                found.render()
            );
            assert_eq!(
                found.design.sources().text(diagnostic.loc.unwrap()),
                Some("S"),
                "{call}: {}",
                found.render()
            );
        }
    }
    for source in [
        "module top;\n  localparam string S = \"ab\";\n  logic y;\n  assign y = $countones((S));\nendmodule",
        "module top;\n  string S = \"ab\";\n  logic y;\n  assign y = $countones(S);\nendmodule",
        "module top;\n  string S[2];\n  logic y;\n  assign y = $countones(S);\nendmodule",
    ] {
        let found = systemverilog(source);
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Unsupported, "{}", found.render());
        assert!(
            diagnostic
                .message
                .starts_with("a dynamically sized bit-stream operand of `$countones`"),
            "{}",
            found.render()
        );
        assert_eq!(
            found.design.sources().text(diagnostic.loc.unwrap()),
            Some("S"),
            "{}",
            found.render()
        );
    }

    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam string S = \"ab\";\n  localparam [7:0] P = 8'hA5;\n",
        "  parameter T = \"ab\";\n",
        "  logic y, z, w, v, u;\n",
        "  assign y = $countones(P), z = $countones(\"ab\"), w = $countbits(P, '1),\n",
        "         v = $isunknown(S[0]), u = $countones(T);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
}

/// A dynamically sized bit-stream operand is read where elaboration
/// evaluates the query through the typing layer's evaluator, in a parameter
/// initializer and in a constant function, as a fixed-size one is (IEEE
/// 1800-2017 §6.24.3, §20.9): a string parameter, an array of strings, and a
/// queue, a dynamic array and an associative array a constant function
/// names. The counts are an `int` and the predicates a `bit`. An operand
/// that is no bit-stream type stays an error of the design at the operand.
#[test]
fn bit_queries_read_dynamically_sized_operands_in_constant_expressions() {
    let found = systemverilog(
        "module top;\n  localparam string S = \"A\"; localparam string SA[2] = '{\"a\", \"A\"}; \
         function automatic int f();\n  struct { int q[$]; } operand; operand.q = '{1, 2};\n  \
         return $countones(operand);\nendfunction\n  \
         function automatic int g();\n  int operand[int]; operand[5] = 3;\n  \
         return $countones(operand);\nendfunction\n  \
         function automatic int h();\n  string operand = \"ab\"; int d[] = '{3, 5};\n  \
         return $countones(operand) * 10 + $countones(d);\nendfunction\n  \
         localparam N = $countones(S), O = $countbits(S, '0), P = $onehot(S), R = $onehot0(S), \
             T = $isunknown(S), U = $countones(SA), V = f(), W = g(), X = h();\nendmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, value) in [("N", 2), ("O", 6), ("U", 5), ("V", 2), ("W", 2), ("X", 64)] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(value, 32, true)),
            "top.{name}"
        );
    }
    for (name, value) in [("P", 0), ("R", 0), ("T", 0)] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(value, 1, false)),
            "top.{name}"
        );
    }

    // An operand that is of no bit-stream type is an error at the operand.
    for body in [
        "localparam real R = 1.5; localparam N = $countones(R);",
        "localparam real RA[2] = '{1.5, 2.5}; localparam N = $countones(RA);",
    ] {
        let found = systemverilog(&format!("module top;\n{body}\nendmodule"));
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("{body}: {}", found.render());
        };
        assert_eq!(
            diagnostic.severity,
            Severity::Error,
            "{body}: {}",
            found.render()
        );
        assert!(
            diagnostic
                .message
                .contains("`$countones` requires a bit-stream expression"),
            "{body}: {}",
            found.render()
        );
    }
}

/// The callee of a doubled-dollar call is a name with a further dollar
/// sign, not the built-in: a process expression reads only the first sigil
/// as the system prefix, so the string operand is not diagnosed as a
/// bit-vector query operand, while the ordinary spelling still is.
#[test]
fn a_doubled_dollar_system_name_is_not_a_bit_vector_query_in_a_process_expression() {
    for name in ["countbits", "countones", "onehot", "onehot0", "isunknown"] {
        let args = if name == "countbits" { "S, '1" } else { "S" };
        for (before, after) in [
            (
                "module top;\n  localparam string S = \"ab\";\n  logic y;\n  assign y = ",
                ";\nendmodule",
            ),
            (
                "module top;\n  localparam string S = \"ab\";\n  int y = ",
                ";\nendmodule",
            ),
        ] {
            let doubled = format!("{before}$${name}({args}){after}");
            let found = systemverilog(&doubled);
            assert!(
                found
                    .diagnostics
                    .iter()
                    .all(|d| !d.message.contains("bit-stream operand")),
                "$${name}: {}",
                found.render()
            );
            // The control: the single-dollar spelling is still reported.
            let single = format!("{before}${name}({args}){after}");
            let found = systemverilog(&single);
            assert!(
                found
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("bit-stream operand")),
                "${name}: {}",
                found.render()
            );
        }
    }
}

/// A parameter of the string type as an operand of a concatenation is read
/// as its characters, by both references: Icarus Verilog 13.0 prints `6162`
/// in `%h` for `T = {S}`, Verilator 5.054 reads `$bits({S})` as 16 and
/// `localparam string T = {S, "cd"};` as `abcd`, and both refuse a typed
/// target, `localparam [15:0] T = {S};`. A concatenation is read by the
/// typing layer's evaluator in a parameter initializer as in a constant
/// function (IEEE 1800-2017 §11.4.12 with §6.16), so `{S}` is a string: a
/// parameter with no written type takes the string type, a string parameter
/// keeps its characters, an integral parameter refuses it, and a function
/// declared `int` cannot return it. A string literal is still the unsigned
/// constant it stands for (IEEE 1364-2005 §2.6.1).
#[test]
fn a_string_operand_of_a_concatenation_is_read_in_an_initializer_and_in_a_constant_function() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam string S = \"ab\";\n",
        "  localparam T = {S}, U = {S, 8'h41};\n",
        "  localparam string V = {S, \"cd\"}, W = {2{S}};\n",
        "  localparam [15:0] L = {\"ab\"};\n",
        "endmodule\n",
    ));
    assert!(!found.has_errors(), "{}", found.render());
    for (name, expected) in [("T", "ab"), ("U", "abA"), ("V", "abcd"), ("W", "abab")] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::Str(expected.as_bytes().to_vec())),
            "{name}"
        );
    }
    assert_eq!(
        top_parameter(&found, "L"),
        Some(Const::int(0x6162, 16, false))
    );

    // An integral parameter takes no string.
    let found = systemverilog(
        "module top;\n  localparam string S = \"ab\";\n  localparam [15:0] T = {S};\nendmodule",
    );
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert_eq!(diagnostic.code, Code::Parameter, "{}", found.render());
    assert_eq!(
        diagnostic.message,
        "`{S}` is a value of type `string`, and the target has type `logic [15:0]`",
        "{}",
        found.render()
    );
    assert_eq!(top_parameter(&found, "T"), None);

    // In a constant function the concatenation is a string too, which a
    // function declared `int` cannot return.
    let found = systemverilog(
        "module top;\n  localparam string S = \"ab\";\n  function automatic int f();\n    return {S};\n  endfunction\n  localparam N = f();\nendmodule",
    );
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert_eq!(diagnostic.code, Code::Parameter, "{}", found.render());
    assert_eq!(
        diagnostic.message,
        "`{S}` is a value of type `string`, and the target has type `int`",
        "{}",
        found.render()
    );
    assert_eq!(
        found.design.sources().text(diagnostic.loc.unwrap()),
        Some("{S}"),
        "{}",
        found.render()
    );

    // Stored in a string, it reads as its characters.
    let found = systemverilog(
        "module top;\n  localparam string S = \"ab\";\n  function automatic int f();\n    string t;\n    t = {S, \"c\"};\n    return t.len() * 10 + t.getc(2);\n  endfunction\n  localparam N = f();\nendmodule",
    );
    assert!(!found.has_errors(), "{}", found.render());
    assert_eq!(
        top_parameter(&found, "N"),
        Some(Const::int(3 * 10 + 99, 32, true))
    );
}

/// A string literal of zero characters given to `$bits` or `$clog2` is the
/// one NUL character, eight bits of zero (IEEE 1364-2005 §2.6.1; IEEE
/// 1800-2017 §5.9): `$bits` gives 8 and `$clog2` 0, as both references
/// give them, so a generate condition does not read 0. Where the literal
/// is a string, it stays a string of zero bytes.
#[test]
fn an_empty_string_literal_given_to_bits_or_clog2_is_one_nul_character() {
    let found = systemverilog(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  localparam W = $bits(\"\"), C = $clog2(\"\");\n",
        "  if (W == 8 && C == 0) begin : expected leaf u(); end\n",
        "  else begin : unexpected leaf v(); end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        top_parameter(&found, "W"),
        Some(Const::int(8, 32, true)),
        "top.W"
    );
    assert_eq!(
        top_parameter(&found, "C"),
        Some(Const::int(0, 32, true)),
        "top.C"
    );
    instance(&found, "top.expected.u");
    assert!(
        found.design.find("top.unexpected").is_none(),
        "{}",
        found.render()
    );

    let found = systemverilog("module top; localparam string S = \"\"; endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "S"), Some(Const::Str(Vec::new())));
}

/// A string literal in parentheses is read by `$bits` and `$clog2` as the
/// literal alone is: the unsigned constant it stands for, eight bits a
/// character (IEEE 1364-2005 §2.6.1, §17.11; IEEE 1800-2017 §5.9, §20.6.2).
#[test]
fn a_string_literal_in_parentheses_given_to_bits_or_clog2_is_read_as_an_unsigned_constant() {
    let found = systemverilog(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  localparam W = $bits((\"A\")), C = $clog2((\"A\"));\n",
        "  localparam WIDE = $bits(((\"AB\"))), LOG = $clog2(((\"AB\")));\n",
        "  localparam EMPTY = $bits((\"\")), EMPTY_LOG = $clog2((\"\"));\n",
        "  if (W == 8 && C == 7 && WIDE == 16 && LOG == 15 && EMPTY == 8 && EMPTY_LOG == 0)\n",
        "    begin : expected leaf u(); end\n",
        "  else begin : unexpected leaf v(); end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("W", 8),
        ("C", 7),
        ("WIDE", 16),
        ("LOG", 15),
        ("EMPTY", 8),
        ("EMPTY_LOG", 0),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(expected, 32, true)),
            "top.{name}"
        );
    }
    instance(&found, "top.expected.u");
    assert!(
        found.design.find("top.unexpected").is_none(),
        "{}",
        found.render()
    );
}

#[test]
fn signing_alone_declares_one_bit_array_elements() {
    use iapyx::design::{Dim, Type};

    let found = systemverilog(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  parameter signed A[2] = '{2, 3};\n",
        "  parameter unsigned B[2] = '{2, 3};\n",
        "  if ($bits(A[0]) == 1 && A[1] < 0 && $bits(B[0]) == 1 && B[1] > 0)\n",
        "    begin : matched leaf u(); end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, signed) in [("top.A", true), ("top.B", false)] {
        let ty = found.design.object(object(&found, name)).ty;
        assert_eq!(
            found.design.r#type(ty),
            &Type {
                element: Element::Logic,
                packed: Vec::new(),
                unpacked: vec![Dim::new(0, 1)],
                signed,
            },
            "{name}"
        );
    }
    instance(&found, "top.matched.u");
}

#[test]
fn a_type_parameter_in_a_generate_condition_reports_the_reference() {
    let found = systemverilog(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  parameter type T = int;\n",
        "  if (T) begin : yes end else begin : no leaf u(); end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:4:7: a type parameter cannot be used as a condition"]
    );
}

#[test]
fn assigning_an_array_with_too_few_dimensions_reports_the_initializer() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam int A[2] = '{1, 2};\n",
        "  localparam int B[2][3] = A;\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:3:28: incompatible unpacked array dimensions: expected an array, found an integer"]
    );
}

/// A cast to a type parameter in the range of a declaration reads the type
/// (IEEE 1800 §6.24.1): `T'(19)` is 4 bits wide for `T = bit [3:0]`, so the
/// range `[T'(19):0]` is `[3:0]`.
#[test]
fn a_cast_to_a_type_parameter_is_read_in_a_declaration_range() {
    use iapyx::design::Dim;

    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter type T = bit [3:0];\n",
        "  wire [T'(19):0] w;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let w = design.object(object(&found, "top.w")).ty;
    assert_eq!(
        design.r#type(w).packed,
        vec![Dim::new(3, 0)],
        "$bits(w) is 4"
    );
}

#[test]
fn constant_primaries_set_the_width_of_a_parameter_cast() {
    use iapyx::typing::{Sign, Value};

    for (expression, width) in [
        ("{2'b01, 2'b00}'(8'hAB)", 4),
        ("{2{2'b01}}'(8'hAB)", 5),
        (r#""\004"'(8'hAB)"#, 4),
    ] {
        let (value, _) = one_parameter("cast width", "", "localparam", expression);
        assert_eq!(value, Value::int(11, width, Sign::Unsigned), "{expression}");
    }
}

/// A size cast `N'(x)` gives the low `N` bits of `x` with the signedness
/// of `x` (IEEE 1800 §6.24.1), read where a constant is: in a parameter, in
/// a declaration range, in a generate condition, as an override and in a
/// defparam. The operand is read as the right side of an assignment to the
/// size is (IEEE 1364-2005 §5.5.2): a context-determined operation computes
/// in at least that many bits, and the result takes the low bits. The size
/// is a constant expression (IEEE 1800 Annex A.8.5), including a parameter
/// name or a constant function call. A real is rounded to the nearest
/// integer, away from zero at a half (IEEE 1364-2005 §4.8.2), and that
/// integer is signed, as Verilator 5.054 reads it; a string literal is the
/// unsigned constant it stands for (IEEE 1364-2005 §2.6.1). Elaboration
/// reads the cast through the typing layer's evaluator (#520), which
/// `tests/typing_sv.rs::casts_convert_to_the_cast_type` reads alone. The
/// values are those Icarus Verilog 13.0 and Verilator 5.054 give, except for
/// a real operand, which Icarus Verilog rejects.
#[test]
fn size_casts_are_read_by_the_typing_layer_where_a_constant_is_read() {
    let found = systemverilog(concat!(
        "module inner #(parameter V = 0); endmodule\n",
        "module top;\n",
        "  localparam [7:0] A = 8'hAB;\n",
        "  localparam signed [7:0] S = -8'sd5;\n",
        "  localparam W = 4;\n",
        "  function automatic int width_of_nibble(); return 4; endfunction\n",
        "  localparam BY_BITS = $bits(4'b0)'(A), BY_FUNCTION = width_of_nibble()'(A);\n",
        "  localparam NARROW = 4'(A), SIGNED_NARROW = 4'(S), WIDE = 12'(A), SIGNED_WIDE = 12'(S);\n",
        "  localparam BY_NAME = W'(A), PARENTHESIZED = (W + 8)'(A), NESTED = 4'(12'(A)), OF_NAME = A'(0);\n",
        "  localparam MINUS = 4'(-3), FILLED = 8'('1), ZERO = 4'('0), UNKNOWN = 4'(4'bx1);\n",
        "  localparam TEXT = 16'(\"AB\"), TEXT_LOW = 8'(\"ABC\"), CONCAT = 4'({A[7:4], S[7:4]});\n",
        "  localparam REAL = 8'(1.5), REAL_NEGATIVE = 8'(-1.9), HALF = 4'(0.5), NEGATIVE_HALF = 4'(-0.5);\n",
        "  localparam real REAL_PARAMETER = -0.5;\n",
        "  localparam FROM_REAL = 4'(REAL_PARAMETER), REAL_LESS = 4'(REAL_PARAMETER) < 0, REAL_HALF = 4'(REAL_PARAMETER) / 2;\n",
        "  localparam SUM = 8'(4'd5 - 4'd8), CARRY = 8'(4'd15 + 4'd1), PRODUCT = 8'(4'd15 * 4'd15);\n",
        "  localparam TRUNCATED = 4'(4'd15 + 4'd1), KEPT = 4'(A + 0), SHIFT = 2'(A >> 4);\n",
        "  localparam ARITHMETIC = 12'(S >>> 1), LOGICAL = 12'(S >> 1);\n",
        "  localparam SIGNED_SUM = 4'(4'sd5 - 4'sd8), WIDE_SUM = 12'(S - 4'sd8);\n",
        "  localparam [15:0] OUTER = 4'(4'd15 + 4'd1);\n",
        "  wire [4'(A)-1:0] w;\n",
        "  inner #(4'(A)) u();\n",
        "  inner #(.V(16'(\"AB\"))) named();\n",
        "  inner d();\n",
        "  defparam d.V = 8'(\"ABC\");\n",
        "  if (4'(S) == -5 && 12'(A) == 171 && $bits(4'(A)) == 4) begin : taken end\n",
        "  else begin : skipped end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("NARROW", Const::int(0xB, 4, false)),
        ("SIGNED_NARROW", Const::int(0xB, 4, true)),
        ("WIDE", Const::int(0xAB, 12, false)),
        ("SIGNED_WIDE", Const::int(0xFFB, 12, true)),
        ("BY_NAME", Const::int(0xB, 4, false)),
        ("BY_BITS", Const::int(0xB, 4, false)),
        ("BY_FUNCTION", Const::int(0xB, 4, false)),
        ("PARENTHESIZED", Const::int(0xAB, 12, false)),
        ("NESTED", Const::int(0xB, 4, false)),
        // The size is the value of the name: `A` is 171, and the signedness
        // is the operand's, so a signed literal gives a signed cast.
        ("OF_NAME", Const::int(0, 171, true)),
        ("MINUS", Const::int(0xD, 4, true)),
        ("FILLED", Const::int(0xFF, 8, false)),
        ("ZERO", Const::int(0, 4, false)),
        ("TEXT", Const::int(0x4142, 16, false)),
        ("TEXT_LOW", Const::int(0x43, 8, false)),
        ("CONCAT", Const::int(0xF, 4, false)),
        ("REAL", Const::int(2, 8, true)),
        ("REAL_NEGATIVE", Const::int(0xFE, 8, true)),
        ("HALF", Const::int(1, 4, true)),
        ("NEGATIVE_HALF", Const::int(0xF, 4, true)),
        ("FROM_REAL", Const::int(0xF, 4, true)),
        ("REAL_LESS", Const::int(1, 1, false)),
        ("REAL_HALF", Const::int(0, 32, true)),
        ("SUM", Const::int(253, 8, false)),
        ("CARRY", Const::int(16, 8, false)),
        ("PRODUCT", Const::int(225, 8, false)),
        ("TRUNCATED", Const::int(0, 4, false)),
        ("KEPT", Const::int(0xB, 4, false)),
        ("SHIFT", Const::int(2, 2, false)),
        ("ARITHMETIC", Const::int(0xFFD, 12, true)),
        ("LOGICAL", Const::int(0x7FD, 12, true)),
        // `4'sd8` is -8 in four bits.
        ("SIGNED_SUM", Const::int(0xD, 4, true)),
        ("WIDE_SUM", Const::int(3, 12, true)),
        // The range around the cast does not reach into it.
        ("OUTER", Const::int(0, 16, false)),
    ] {
        assert_eq!(top_parameter(&found, name), Some(expected), "top.{name}");
    }
    assert_eq!(
        top_parameter(&found, "UNKNOWN"),
        Some(Const::Int {
            value: Vec4::parse("xxx1").unwrap(),
            signed: false,
        })
    );
    assert_eq!(
        found
            .design
            .r#type(found.design.object(object(&found, "top.w")).ty)
            .packed,
        vec![Dim::new(10, 0)],
        "`[4'(A)-1:0]` is `[10:0]`"
    );
    for (name, expected) in [
        ("u.V", Const::int(0xB, 4, false)),
        ("named.V", Const::int(0x4142, 16, false)),
        ("d.V", Const::int(0x43, 8, false)),
    ] {
        assert_eq!(top_parameter(&found, name), Some(expected), "top.{name}");
    }
    assert!(found.design.find("top.taken").is_some());
    assert!(found.design.find("top.skipped").is_none());
}

/// A cast to an integer type of a string literal, a cast of a `string`
/// parameter, a cast to `realtime` or to `shortreal` and a `const'` cast are
/// read as the typing layer reads them, as Verilator 5.054 does (IEEE 1800
/// §6.24.1, §6.24.2), where the elaborator's own evaluator reported each as
/// not elaborated yet (#520). A cast to a real reads an integral value by
/// its known bits and a string by its bytes (IEEE 1364-2005 §2.6.1, §4.8.2),
/// as both references do. Icarus Verilog 13.0 reads `longint'("a")` as 0.
#[test]
fn casts_the_elaborator_did_not_read_are_read_by_the_typing_layer() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter P = 8;\n",
        "  localparam string S = \"abc\";\n",
        "  localparam X = 4'bx010;\n",
        "  localparam bit [3:0] B = 4'b1010;\n",
        "  localparam BIT = bit'(\"a\"), INT = int'(\"a\"), LONG = longint'(\"a\"), UNSIGNED = unsigned'(\"a\");\n",
        "  localparam OF_STRING = int'(S);\n",
        "  localparam real REALTIME = realtime'(P), SHORTREAL = shortreal'(P);\n",
        "  localparam CONST = const'(P), CONST_B = const'(B);\n",
        "  localparam real OF_UNKNOWN = real'(8'hx1), OF_X = real'(X), REAL_OF_STRING = real'(S);\n",
        "  localparam real SHORTREAL_UNKNOWN = shortreal'(X);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("BIT", Const::int(1, 1, false)),
        ("INT", Const::int(97, 32, true)),
        ("LONG", Const::int(97, 64, true)),
        ("UNSIGNED", Const::int(97, 8, false)),
        ("OF_STRING", Const::int(6382179, 32, true)),
        ("CONST", Const::int(8, 32, true)),
        ("CONST_B", Const::int(10, 4, false)),
    ] {
        assert_eq!(top_parameter(&found, name), Some(expected), "top.{name}");
    }
    for (name, expected) in [
        ("REALTIME", 8.0),
        ("SHORTREAL", 8.0),
        ("OF_UNKNOWN", 1.0),
        ("OF_X", 2.0),
        ("REAL_OF_STRING", 6382179.0),
        ("SHORTREAL_UNKNOWN", 2.0),
    ] {
        assert_eq!(real_parameter(&found, name), expected, "top.{name}");
    }
    // A `bit` cast of a value with an unknown bit reads 0 (IEEE 1800
    // §6.11.2), and an `int'` cast of a string literal is read in a range.
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam X = 4'bx010;\n",
        "  localparam [7:0] LOW = bit'(X);\n",
        "  wire [int'(\"a\") - 90:0] w;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "LOW"), Some(Const::int(0, 8, false)));
    assert_eq!(
        found
            .design
            .r#type(found.design.object(object(&found, "top.w")).ty)
            .packed,
        vec![Dim::new(7, 0)],
        "`[int'(\"a\") - 90:0]` is `[7:0]`"
    );
}

/// The size of a size cast shall be a positive constant integer and its
/// operand an integral value (IEEE 1800 §6.24.1); a string value is none,
/// where a string literal is the constant it stands for (IEEE 1364-2005
/// §2.6.1), and a byte with an `x` or a `z` bit names no character of a
/// string. `$signed` and `$unsigned` take one integral argument, by a bare
/// system identifier and with no `with` clause (IEEE 1364-2005 §5.5.2; IEEE
/// 1800-2017 §11.7, Annex A.8.2). Icarus Verilog 13.0 and Verilator 5.054
/// refuse each. Each is an error where it is written, in the words of the
/// typing layer's evaluator, which elaboration reads the family with
/// (#520). An invalid size is the one error: its operand is not read.
#[test]
fn casts_and_the_sign_functions_report_invalid_uses_as_the_typing_layer_does() {
    const SIZE: &str = "the size of a cast shall be a positive constant integer";
    const INTEGRAL: &str =
        "the operand of a size cast shall be an integral value, and this is a string";
    let source = |declarations: &str, initializer: &str| {
        format!("module top;\n  {declarations}\n  localparam X = {initializer};\nendmodule\n")
    };
    let cast = "localparam [7:0] A = 8'hAB;";
    let string = "localparam string S = \"AB\"; localparam X4 = 4'bx010;";
    for (declarations, initializer, column, message) in [
        (cast, "0'(A)", 18, format!("{SIZE}, and this is 0")),
        (cast, "(-4)'(A)", 18, format!("{SIZE}, and this is -4")),
        (
            cast,
            "4'bx'(A)",
            18,
            format!("{SIZE}, and this is a number with an `x` or a `z` bit"),
        ),
        (cast, "(2.5)'(A)", 18, format!("{SIZE}, and this is a real")),
        (
            "localparam [7:0] A = 8'hAB; localparam real W = 4.0;",
            "W'(A)",
            18,
            format!("{SIZE}, and this is a real"),
        ),
        (
            "localparam [7:0] A = 8'hAB; localparam X4 = 4'bx010;",
            "(X4)'(A)",
            18,
            format!("{SIZE}, and this is a number with an `x` or a `z` bit"),
        ),
        (string, "S'(A)", 18, format!("{SIZE}, and this is a string")),
        (string, "8'(S)", 20, INTEGRAL.to_owned()),
        (string, "(16)'(S)", 23, INTEGRAL.to_owned()),
        (
            string,
            "string'(X4)",
            26,
            "the operand of a cast to `string` holds an `x` or a `z` bit, which names no \
             character"
                .to_owned(),
        ),
        (
            "localparam [7:0] A = 8'hAB; localparam int M[2] = '{1, 2};",
            "M'(A)",
            18,
            format!("{SIZE}, and this is a int $ [0:1]"),
        ),
        (
            cast,
            "(1 << 30)'(A)",
            18,
            "the size of a cast would be 1073741824 bits wide: the widest a value may be is \
             1048576"
                .to_owned(),
        ),
        (
            "localparam string S = \"A\";",
            "$signed(S)",
            18,
            "`$signed` needs an integral argument, and this is a string".to_owned(),
        ),
        (
            cast,
            "$signed(1.5)",
            18,
            "`$signed` needs an integral argument, and this is a real".to_owned(),
        ),
        (
            "localparam real R = 1.5;",
            "$unsigned(R)",
            18,
            "`$unsigned` needs an integral argument, and this is a real".to_owned(),
        ),
        (
            "localparam type T = int;",
            "$unsigned(T)",
            18,
            "`int` is a type, not a value".to_owned(),
        ),
        (
            "localparam int M[2] = '{1, 2};",
            "$signed(M)",
            18,
            "`$signed` needs an integral argument, and this is a int $ [0:1]".to_owned(),
        ),
        (
            cast,
            "$signed(A,)",
            18,
            "`$signed` takes one argument".to_owned(),
        ),
        (
            cast,
            "$unsigned(A,)",
            18,
            "`$unsigned` takes one argument".to_owned(),
        ),
        (
            cast,
            "$signed(A, A)",
            18,
            "`$signed` takes one argument".to_owned(),
        ),
        (
            cast,
            "$unsigned()",
            18,
            "`$unsigned` takes one argument".to_owned(),
        ),
        (
            cast,
            "$signed(.x(A))",
            26,
            "`$signed` takes no named argument".to_owned(),
        ),
        (
            cast,
            "$signed.foo(A)",
            18,
            "`$signed` requires a bare system function identifier".to_owned(),
        ),
        (
            cast,
            "$signed[0](A)",
            18,
            "`$signed` requires a bare system function identifier".to_owned(),
        ),
        (
            cast,
            "$signed(A) with (item == 1)",
            29,
            "`$signed` does not accept a `with` clause".to_owned(),
        ),
    ] {
        let found = systemverilog(&source(declarations, initializer));
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:3:{column}: {message}")],
            "{initializer}: {}",
            found.render()
        );
        assert_eq!(found.diagnostics[0].code, Code::Parameter, "{initializer}");
    }

    // An invalid size is the one error: the operand is not read.
    let found = systemverilog(&source(cast, "0'(NOPE)"));
    assert_eq!(
        problems(&found, Severity::Error),
        [format!("top.sv:3:18: {SIZE}, and this is 0")]
    );

    let text = source(cast, "4'(A)");
    let at = text.find("4'(").unwrap() + 1;
    let column = text[..at].rsplit('\n').next().unwrap().chars().count() + 1;
    let verilog = plain(&text);
    assert!(
        problems(&verilog, Severity::Error)
            .contains(&format!("top.v:3:{column}: expected `;`, found `'`")),
        "{}",
        verilog.render()
    );
}

/// The size of a size cast is a constant expression (IEEE 1800 §6.24.1,
/// §11.2.1), so an input of a constant function is a variable in it,
/// whatever value the call supplied. Icarus Verilog 13.0 refuses
/// `n'(8'hAB)` and `(n + 1)'(8'hAB)` in the body of `nibble` at `n`, `A
/// reference to a net or variable (`n') is not allowed in a constant
/// expression.`, and Verilator 5.050 refuses both at `n`, `Expecting
/// expression to be constant, but variable isn't const: 'n'`. The input is
/// the one error, at the input, and no parameter takes a value from the
/// call. A module localparam is a constant in the same place, and a
/// function input stays legal as the operand of a size cast: both
/// references give `Q = 11` and `w` of 11 bits for `N'(8'hAB)` with
/// `N = 4` and for `(N + 1)'(8'hAB)` with `N = 3`, and `Q = -5` and `w`
/// of 7 bits for `4'(n)` called with `8'hAB`.
#[test]
fn a_function_input_is_no_size_of_a_size_cast() {
    const VARIABLE: &str =
        "is a variable: a constant expression may only read parameters, localparams, specparams, \
         genvars and the members of enums";
    let source = |constant: &str, body: &str, argument: &str| {
        format!(
            "module top;\n  \
             {constant}\n  \
             function automatic int nibble(input int n);\n    return {body};\n  endfunction\n  \
             localparam Q = nibble({argument});\n  \
             wire [Q-1:0] w;\n\
             endmodule\n"
        )
    };
    for (body, argument, column) in [("n'(8'hAB)", "4", 12), ("(n + 1)'(8'hAB)", "3", 13)] {
        let found = systemverilog(&source("localparam int N = 4;", body, argument));
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:4:{column}: `n` {VARIABLE}")],
            "{body}: {}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "Q"), None, "{body}");
    }
    for (constant, body, argument, value, range) in [
        (
            "localparam int N = 4;",
            "N'(8'hAB)",
            "0",
            Const::int(11, 32, true),
            Dim::new(10, 0),
        ),
        (
            "localparam int N = 3;",
            "(N + 1)'(8'hAB)",
            "0",
            Const::int(11, 32, true),
            Dim::new(10, 0),
        ),
        (
            "",
            "4'(n)",
            "8'hAB",
            Const::int(-5i64 as u64, 32, true),
            Dim::new(-6, 0),
        ),
    ] {
        let found = systemverilog(&source(constant, body, argument));
        assert!(found.diagnostics.is_empty(), "{body}: {}", found.render());
        assert_eq!(top_parameter(&found, "Q"), Some(value), "{body}");
        assert_eq!(
            found
                .design
                .r#type(found.design.object(object(&found, "top.w")).ty)
                .packed,
            vec![range],
            "{body}"
        );
    }
}

/// `$signed(x)` and `$unsigned(x)` give the bits of `x` at the width of
/// `x`, read with that signedness (IEEE 1364-2005 §5.5.2; IEEE 1800-2017
/// §11.7), in either language, in a parameter, in a declaration range, as
/// an override and in a generate condition. In a sum or a comparison, an
/// operand that is not signed makes the whole expression unsigned.
/// Elaboration reads them through the typing layer's evaluator (#520). The
/// values are those Icarus Verilog 13.0 and Verilator 5.054 give.
#[test]
fn sign_functions_are_read_by_the_typing_layer_where_a_constant_is_read() {
    let text = concat!(
        "module inner #(parameter V = 0); endmodule\n",
        "module top;\n",
        "  localparam [7:0] A = 8'hAB;\n",
        "  localparam signed [7:0] S = -8'sd5;\n",
        "  localparam bit [3:0] B = 4'b1010;\n",
        "  localparam SIGNED_A = $signed(A), UNSIGNED_S = $unsigned(S);\n",
        "  localparam SIGNED_CAST = $signed(4'(A)), UNSIGNED_CAST = $unsigned(4'(S));\n",
        "  localparam SIGNED_TEXT = $signed(\"AB\"), UNSIGNED_TEXT = $unsigned((\"A\"));\n",
        "  localparam SIGNED_PAIR = $signed({A, A}), SIGNED_SELECT = $signed(A[3:0]);\n",
        "  localparam SIGNED_B = $signed(B), UNSIGNED_B = $unsigned(B);\n",
        "  localparam [8:0] SUM = $signed(A) + $unsigned(S), CASTS = 4'(A) + 4'(S);\n",
        "  localparam DIFFERENCE = $signed(S) - $unsigned(A);\n",
        "  localparam SHIFTED = $signed(A) >>> 2, NEGATED = -$unsigned(S);\n",
        "  localparam QUOTIENT = $unsigned(S) / 2, SIGNED_QUOTIENT = $signed(S) / 2;\n",
        "  localparam COMPARE = $signed(S) < A, SIGNED_COMPARE = $signed(S) < $signed(A);\n",
        "  wire [$unsigned(4'sd3)-1:0] w;\n",
        "  inner #($signed(A)) u();\n",
        "  if ($unsigned(S) == 251 && $signed(A) < 0 && $bits($unsigned(S)) == 8)\n",
        "    begin : taken end\n",
        "  else begin : skipped end\n",
        "endmodule\n",
    );
    let found = systemverilog(text);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("SIGNED_A", Const::int(0xAB, 8, true)),
        ("UNSIGNED_S", Const::int(0xFB, 8, false)),
        ("SIGNED_CAST", Const::int(0xB, 4, true)),
        ("UNSIGNED_CAST", Const::int(0xB, 4, false)),
        ("SIGNED_TEXT", Const::int(0x4142, 16, true)),
        ("UNSIGNED_TEXT", Const::int(0x41, 8, false)),
        ("SIGNED_PAIR", Const::int(0xABAB, 16, true)),
        ("SIGNED_SELECT", Const::int(0xB, 4, true)),
        ("SIGNED_B", Const::int(10, 4, true)),
        ("UNSIGNED_B", Const::int(10, 4, false)),
        ("SUM", Const::int(422, 9, false)),
        ("CASTS", Const::int(22, 9, false)),
        ("DIFFERENCE", Const::int(80, 8, false)),
        ("SHIFTED", Const::int(0xEA, 8, true)),
        ("NEGATED", Const::int(5, 8, false)),
        // The unsized `2` makes each quotient 32 bits wide.
        ("QUOTIENT", Const::int(125, 32, false)),
        ("SIGNED_QUOTIENT", Const::int(0xFFFF_FFFE, 32, true)),
        ("COMPARE", Const::int(0, 1, false)),
        // -5 is not less than -85.
        ("SIGNED_COMPARE", Const::int(0, 1, false)),
    ] {
        assert_eq!(top_parameter(&found, name), Some(expected), "top.{name}");
    }
    assert_eq!(
        found
            .design
            .r#type(found.design.object(object(&found, "top.w")).ty)
            .packed,
        vec![Dim::new(2, 0)]
    );
    assert_eq!(
        top_parameter(&found, "u.V"),
        Some(Const::int(0xAB, 8, true))
    );
    assert!(found.design.find("top.taken").is_some());
    assert!(found.design.find("top.skipped").is_none());

    // The same, read as Verilog-2005.
    let verilog = plain(concat!(
        "module top;\n",
        "  localparam [7:0] A = 8'hAB;\n",
        "  localparam signed [7:0] S = -8'sd5;\n",
        "  localparam P = $signed(A), Q = $unsigned(S), R = $signed(A) >>> 2;\n",
        "endmodule\n",
    ));
    assert!(verilog.diagnostics.is_empty(), "{}", verilog.render());
    for (name, expected) in [
        ("P", Const::int(0xAB, 8, true)),
        ("Q", Const::int(0xFB, 8, false)),
        ("R", Const::int(0xEA, 8, true)),
    ] {
        assert_eq!(top_parameter(&verilog, name), Some(expected), "{name}");
    }
}

/// An unsigned vector of `width` bits, as the typing layer holds it.
fn unsigned(width: u32, value: u128) -> iapyx::typing::Value {
    iapyx::typing::Value::Int(Vec4::from_u128(width, value), iapyx::typing::Sign::Unsigned)
}

/// A real, as the typing layer holds it.
fn real_value(value: f64) -> iapyx::typing::Value {
    iapyx::typing::Value::Real(value)
}

/// An operator row of the two evaluators, with the value the typing
/// evaluator reads and elaboration reads through it (#517): the rows the
/// measurement of #511 found differing, and the rows #513, #524, #553 and
/// #518 settled. `!` reads the truth of a real, a NaN included (IEEE
/// 1364-2005 Table 5-22; IEEE 1800-2017 §11.4.9, Table 11-21); a string
/// literal is the packed constant of its characters (§5.9), and `!` of a
/// nonempty string parameter is 0 (§11.4.9, Table 11-21); an integral
/// operand with an unknown bit reads as a real by its known bits, an `x` or
/// a `z` reading 0 (IEEE 1364-2005 §4.8.2), in a real operator and in a real
/// conditional, where only the arm a known condition selects is evaluated
/// (IEEE 1800-2017 §11.4.11); a NaN compares as IEEE 754 reads it; and an
/// unsized decimal is 32 signed bits (IEEE 1364-2005 Table 5-22), so the
/// product of two beyond 32 bits is 0 in 32 signed bits. An unknown bit
/// propagates through an operator, as `7 / 0` gives `x` and `8'hzz` keeps
/// its `z` bits.
fn operator_rows() -> Vec<(&'static str, iapyx::typing::Value)> {
    vec![
        ("!R", unsigned(1, 0)),
        ("!NAN", unsigned(1, 0)),
        ("!INF", unsigned(1, 0)),
        ("!(R - R)", unsigned(1, 1)),
        ("-R", real_value(-2.5)),
        ("!S", unsigned(1, 0)),
        ("-\"abc\"", unsigned(24, 0x9e9d9d)),
        ("!\"abc\"", unsigned(1, 0)),
        // With an unsized decimal the sum is 32 bits wide (IEEE 1364-2005
        // Table 5-22).
        ("\"a\" + 1", unsigned(32, 98)),
        ("-8'h61", unsigned(8, 0x9f)),
        ("~\"a\"", unsigned(8, 0x9e)),
        ("\"a\" * 2", unsigned(32, 0xc2)),
        ("!\"\"", unsigned(1, 1)),
        (
            "\"a\" ? 1 : 2",
            iapyx::typing::Value::Int(Vec4::from_u128(32, 1), iapyx::typing::Sign::Signed),
        ),
        ("8'hx1 + 0.5", real_value(1.5)),
        ("1.5 * 8'hx1", real_value(1.5)),
        ("8'hx1 / 2.0", real_value(0.5)),
        ("8'hx - 0.25", real_value(-0.25)),
        ("1 ? 8'hx1 : 2.0", real_value(1.0)),
        ("0 ? 2.0 : 8'hx1", real_value(1.0)),
        ("8'h1x < 2.0", unsigned(1, 0)),
        ("X + 0.0", real_value(2.0)),
        ("NAN == NAN", unsigned(1, 0)),
        ("NAN != NAN", unsigned(1, 1)),
        ("NAN < 1.0", unsigned(1, 0)),
        ("NAN > 1.0", unsigned(1, 0)),
        (
            "4294967296 * 4294967296",
            iapyx::typing::Value::Int(Vec4::from_u128(32, 0), iapyx::typing::Sign::Signed),
        ),
        (
            "8'hx + 1",
            iapyx::typing::Value::Int(Vec4::filled(32, Bit::X), iapyx::typing::Sign::Unsigned),
        ),
        (
            "7 / 0",
            iapyx::typing::Value::Int(Vec4::filled(32, Bit::X), iapyx::typing::Sign::Signed),
        ),
        (
            "8'hzz",
            iapyx::typing::Value::Int(Vec4::filled(8, Bit::Z), iapyx::typing::Sign::Unsigned),
        ),
        ("1'b1 ? 4'h5 : 4'hx", unsigned(4, 5)),
        (
            "1'bx ? 4'h5 : 4'hA",
            iapyx::typing::Value::Int(Vec4::filled(4, Bit::X), iapyx::typing::Sign::Unsigned),
        ),
    ]
}

/// The real a parameter holds, for a test of the functions that give one.
fn real_parameter(found: &Elaborated, name: &str) -> f64 {
    match top_parameter(found, name) {
        Some(Const::Real(value)) => value,
        other => panic!("top.{name} is {other:?}, not a real"),
    }
}

/// The real a parameter holds at a path of the design.
fn real_at(found: &Elaborated, path: &str) -> f64 {
    let Some(Found::Object(id)) = found.design.find(path) else {
        panic!("{path} is not in the design");
    };
    match &found.design.object(id).kind {
        ObjKind::Param { value, .. } => match value.as_ref() {
            Some(Const::Real(value)) => *value,
            other => panic!("{path} is {other:?}, not a real"),
        },
        _ => panic!("{path} is not a parameter"),
    }
}

/// A real parameter reads an integral value with `x` or `z` bits by its
/// known bits, each unknown bit 0 and the others kept, wherever its value
/// is given: in a parameter initializer, from a literal, a name or a select
/// of one, in an element of an array of reals, in an instance override, in
/// a defparam value and in a generate block. A cast to `real` reads its
/// operand the same way, and a string literal as the unsigned constant it
/// stands for (IEEE 1364-2005 §2.6.1, §5.4.1; IEEE 1800 §6.24.1). Icarus
/// Verilog 13.0 and Verilator 5.054 read each so.
#[test]
fn a_real_parameter_reads_an_integral_value_by_its_known_bits() {
    let found = systemverilog(
        r#"module inner #(parameter real R = 1.5) (input logic [7:0] a);
  localparam real L = R;
  initial $display("%m R=%0d L=%0d", R, L);
endmodule
module top;
  localparam [15:0] P = 16'hAB;
  localparam real A = 8'hx, B = 8'bz, C = 4'b1x01, D = P[11:4], E = 8'hA5, F = 8'shFE, G = "AB";
  localparam real U [0:2] = '{8'hx1, 2.5, 8'hzz};
  localparam real M = U[0], N = U[1], O = U[2];
  localparam I = real'(8'hx1), J = real'(8'shFE), K = real'("AB"), Q = real'(3.5);
  inner u0();
  inner u1();
  inner #(.R(8'hx7)) u2();
  defparam u0.R = 8'hx3;
  if (A == 0.0 && C == 9.0 && D == 10.0 && M == 1.0) begin : taken
    localparam real T = 8'hx5;
    initial $display("%m T=%0d", T);
  end else begin : skipped
    initial $display("%m");
  end
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("A", 0.0),
        ("B", 0.0),
        ("C", 9.0),
        ("D", 10.0),
        ("E", 165.0),
        ("F", -2.0),
        ("G", 16706.0),
        ("M", 1.0),
        ("N", 2.5),
        ("O", 0.0),
        ("I", 1.0),
        ("J", -2.0),
        ("K", 16706.0),
        ("Q", 3.5),
        ("u0.R", 3.0),
        ("u0.L", 3.0),
        ("u1.R", 1.5),
        ("u2.R", 7.0),
        ("u2.L", 7.0),
        ("taken.T", 5.0),
    ] {
        let value = real_at(&found, &format!("top.{name}"));
        assert_eq!(value, expected, "top.{name}");
    }
    assert!(
        found.design.find("top.skipped").is_none(),
        "the condition is true: {}",
        found.render()
    );
    // The same initializer in Verilog-2005.
    let found = plain(concat!(
        "module top;\n",
        "  parameter real R = 8'hx1;\n",
        "  localparam real A = 8'hx, B = 8'bz, C = 4'b1x01, D = R;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [("A", 0.0), ("B", 0.0), ("C", 9.0), ("D", 1.0)] {
        assert_eq!(
            real_at(&found, &format!("top.{name}")),
            expected,
            "top.{name}"
        );
    }
}

/// A string's entire unsigned magnitude is rounded to a real once, as
/// Icarus Verilog 13.0 reads it, in a parameter initializer and a cast.
#[test]
fn a_wide_string_is_rounded_once_when_read_as_a_real() {
    let found = systemverilog(
        r#"module top;
  localparam string S = "L8g5ubbb";
  localparam real R = S;
  localparam T = real'(S);
  localparam real L = "L8g5ubbb";
endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let expected = f64::from_bits(0x43d3_0e19_cd5d_5899);
    for name in ["R", "T", "L"] {
        assert_eq!(real_parameter(&found, name), expected, "top.{name}");
    }
}

/// A cast to `real` of an operand that is no number is an error at the
/// operand, as Verilator 5.054 refuses it. The typing layer's evaluator
/// reports it for elaboration, in its words.
#[test]
fn a_cast_to_real_of_a_value_that_is_no_number_is_reported_at_the_operand() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam real A [0:1] = '{1.5, 2.5};\n",
        "  localparam R = real'(A);\n",
        "  localparam S = string'(A);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:3:24: the operand of a cast to `real` shall be an integral value, a real \
             or a string, and this is real $ [0:1]",
            "top.sv:4:26: the operand of a cast to `string` shall be an integral value or a string, \
             and this is real $ [0:1]",
        ],
        "{}",
        found.render()
    );
}

/// The static cast and string assignment rules (IEEE 1800-2017 §6.16,
/// §6.22.4, §6.24.1) do not allow a real to be cast to a string.
#[test]
fn a_real_to_string_cast_is_reported_at_the_operand() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam real R = 2.5;\n",
        "  localparam string S = string'(R);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:3:33: the operand of a cast to `string` shall be an integral value or a string, and this is real"],
        "{}",
        found.render()
    );
}

/// Signing casts preserve the declared type and the state the operand
/// contributes to enclosing operators (IEEE 1800-2017 §6.24.1, §11.3.4).
#[test]
fn signing_casts_contribute_the_same_state_in_parameters_and_constant_functions() {
    for (expression, index, expected) in [
        ("!(signed'(A + 8'd0))", 9, 2),
        ("!(unsigned'(A + 8'd0))", 9, 2),
        ("!(signed'(A + 8'd0) + 8'd0)", 9, 2),
        ("!(1'b1 ? A : unsigned'(A + 8'd0))", 9, 2),
        ("!(signed'(A / 8'd0 & 8'd0))", 9, 2),
        ("!(signed'(A / 8'd0))", 9, 1),
        ("!(signed'(C + 8'd0))", 9, 1),
        ("!(signed'(8'h5a))", 9, 1),
        ("signed'(A + 8'd0)", 19, 1),
        ("unsigned'(A + 8'd0)", 19, 1),
        ("signed'(A)", 19, 2),
    ] {
        let found = systemverilog(&format!(
            "module top;
              localparam bit [7:0] A = 8'h5a;
              localparam logic [7:0] C = 8'h5a;
              localparam P = {expression};
              localparam Q = {{P,P}};
              function automatic logic fn();
                localparam P = {expression};
                localparam Q = {{P,P}};
                return Q[{index}];
              endfunction
              wire [(Q[{index}] === 1'b0 ? 2 : 1):0] module_result;
              wire [(fn() === 1'b0 ? 2 : 1):0] fn_result;
            endmodule"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{expression}: {}",
            found.render()
        );
        for name in ["module_result", "fn_result"] {
            let object = found.design.object(object(&found, &format!("top.{name}")));
            assert_eq!(
                found.design.r#type(object.ty).packed,
                vec![Dim::new(expected, 0)],
                "{expression}: {name}"
            );
        }
    }
}

/// The shared literal reader keeps the low 32 bits of a plain decimal,
/// including when a conditional reads it inline or inside a constant function.
#[test]
fn a_wide_decimal_predicate_selects_the_same_arm_named_or_inline() {
    let found = systemverilog(
        "module top;\n  localparam W = 4294967296;\n  \
         localparam DIRECT = 4294967296 ? 1 : 2;\n  localparam NAMED = W ? 1 : 2;\n  \
         function int choose(); return 4294967296 ? 1 : 2; endfunction\n  \
         localparam CALLED = choose();\n  endmodule\n",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["DIRECT", "NAMED", "CALLED"] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(2, 32, true)),
            "{name}"
        );
    }
}

/// The mathematical functions (IEEE 1364-2005 §17.11; IEEE 1800-2017 §20.8)
/// and `$itor`, `$rtoi`, `$realtobits` and `$bitstoreal` (IEEE 1364-2005
/// §17.4; IEEE 1800-2017 §20.4) are read where a constant expression
/// stands, in a parameter initializer, a declaration range, a generate
/// condition, an instance override and a defparam value, in either language:
/// elaboration reads them with the typing layer's evaluator, in the scope
/// of the call (#524). An `x` or a `z` bit of an integral argument reads 0
/// where it becomes a real (§4.8.2), as Icarus Verilog 13.0 and Verilator
/// 5.054 read it. `$rtoi` truncates a real toward zero and keeps the low 32
/// bits of a real beyond an `integer` or of an integral operand wider than
/// one, as Icarus Verilog 13.0 reads it, where Verilator 5.054 gives
/// -2147483648; `$realtobits` and `$bitstoreal` are read as Verilator 5.054
/// reads them, where Icarus Verilog 13.0 refuses them in a parameter
/// initializer. `docs/elaboration-coverage.md` records each disagreement.
#[test]
fn mathematical_functions_and_conversions_are_read_where_a_constant_expression_stands() {
    let text = concat!(
        "module inner #(parameter V = 1); endmodule\n",
        "module top;\n",
        "  parameter N = 10;\n",
        "  localparam XN = 4'bx010;\n",
        "  localparam real LN = $ln(N), LOG = $log10(1000.0), EXP = $exp(1.0), SQRT = $sqrt(144.0);\n",
        "  localparam real POW = $pow(2, 10), FLOOR = $floor(2.7), CEIL = $ceil(2.3), HYPOT = $hypot(3, 4);\n",
        "  localparam real SIN = $sin(2), COS = $cos(2), TAN = $tan(0.5), ATAN2 = $atan2(1, 1);\n",
        "  localparam real ASIN = $asin(0.5), ACOS = $acos(0.5), ATAN = $atan(2);\n",
        "  localparam real SINH = $sinh(1), COSH = $cosh(1), TANH = $tanh(1);\n",
        "  localparam real ASINH = $asinh(1), ACOSH = $acosh(2), ATANH = $atanh(0.5);\n",
        "  localparam real SIGNED = $ln(-8'sd1), UNKNOWN = $ln(8'hx1), LNX = $ln(XN), TEXT = $ln(\"A\"), NESTED = $sqrt($pow(3, 2));\n",
        "  localparam int BITS = $clog2($rtoi($pow(2, 10)));\n",
        "  localparam [7:0] A = 8'hFF;\n",
        "  localparam signed [7:0] S = -8'sd1;\n",
        "  localparam real R = -2.5;\n",
        "  localparam real I = $itor(3), IS = $itor(S), IA = $itor(A), IX = $itor(8'hx1), IXN = $itor(XN), IT = $itor(\"A\");\n",
        "  localparam integer T = $rtoi(2.7), TN = $rtoi(-2.7), TR = $rtoi(R), TX = $rtoi($ln(-1));\n",
        "  localparam integer TW = $rtoi(1.5e18), TI = $rtoi(64'd8589934593), TT = $rtoi(\"A\");\n",
        "  localparam integer TK = $rtoi(8'hx1), TA = $rtoi(A), TS = $rtoi(S), TB = $rtoi(\"\\377\");\n",
        "  localparam [63:0] B = $realtobits(1.5), BN = $realtobits(R), BI = $realtobits(A), BX = $realtobits(8'hx), BXN = $realtobits(XN);\n",
        "  localparam [31:0] BL = $realtobits(1.5);\n",
        "  localparam real D = $bitstoreal(64'hC000400000000000), DB = $bitstoreal(B), DA = $bitstoreal(A);\n",
        "  localparam real DX = $bitstoreal(64'hxxxx000000000000), INF = $bitstoreal(64'h7FF0000000000000);\n",
        "  wire [$rtoi($pow(2, 3)) - 1:0] w;\n",
        "  wire [$rtoi(64'd8589934593):0] wide;\n",
        "  inner #($rtoi($pow(2, 4))) u();\n",
        "  inner d();\n",
        "  defparam d.V = $rtoi($sqrt(256.0));\n",
        "  if ($itor(3) == 3.0 && $rtoi(2.7) == 2 && $bitstoreal($realtobits(R)) == R && $ln(8'hx1) == 0.0)\n",
        "    begin : taken end\n",
        "  else begin : skipped end\n",
        "endmodule\n",
    );
    let found = systemverilog(text);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("LN", 10f64.ln()),
        ("LOG", 3.0),
        ("EXP", std::f64::consts::E),
        ("SQRT", 12.0),
        ("POW", 1024.0),
        ("FLOOR", 2.0),
        ("CEIL", 3.0),
        ("HYPOT", 5.0),
        ("SIN", 2f64.sin()),
        ("COS", 2f64.cos()),
        ("TAN", 0.5f64.tan()),
        ("ATAN2", std::f64::consts::FRAC_PI_4),
        ("ASIN", 0.5f64.asin()),
        ("ACOS", 0.5f64.acos()),
        ("ATAN", 2f64.atan()),
        ("SINH", 1f64.sinh()),
        ("COSH", 1f64.cosh()),
        ("TANH", 1f64.tanh()),
        ("ASINH", 1f64.asinh()),
        ("ACOSH", 2f64.acosh()),
        ("ATANH", 0.5f64.atanh()),
        ("UNKNOWN", 0.0),
        // The unknown bit reads 0 and the known one is kept: `4'bx010` is 2.
        ("LNX", 2f64.ln()),
        ("TEXT", 65f64.ln()),
        ("NESTED", 3.0),
        ("I", 3.0),
        ("IS", -1.0),
        ("IA", 255.0),
        ("IX", 1.0),
        ("IXN", 2.0),
        ("IT", 65.0),
        ("D", -2.03125),
        ("DB", 1.5),
        ("DA", f64::from_bits(255)),
    ] {
        let value = real_parameter(&found, name);
        assert!(
            (value - expected).abs() <= 1e-9 * expected.abs().max(1.0),
            "top.{name} is {value}, not {expected}"
        );
    }
    assert_eq!(real_parameter(&found, "INF"), f64::INFINITY);
    // The logarithm of -1 is not a number, and the bits of an `x` are not
    // the bits of a real.
    assert!(real_parameter(&found, "SIGNED").is_nan());
    assert!(real_parameter(&found, "DX").is_nan());
    assert_eq!(
        top_parameter(&found, "TX"),
        Some(Const::Int {
            value: Vec4::parse(&"x".repeat(32)).unwrap(),
            signed: true,
        })
    );
    for (name, expected) in [
        ("BITS", Const::int(10, 32, true)),
        ("T", Const::int(2, 32, true)),
        ("TN", Const::int(-2i64 as u64, 32, true)),
        ("TR", Const::int(-2i64 as u64, 32, true)),
        // 1.5e18 keeps its low 32 bits, and the wide literal its low ones.
        ("TW", Const::int(0x7b16_0000, 32, true)),
        ("TI", Const::int(1, 32, true)),
        ("TT", Const::int(65, 32, true)),
        ("TK", Const::int(1, 32, true)),
        ("TA", Const::int(255, 32, true)),
        ("TS", Const::int(u32::MAX as u64, 32, true)),
        ("TB", Const::int(255, 32, true)),
        ("B", Const::int(0x3FF8_0000_0000_0000, 64, false)),
        ("BN", Const::int(0xC004_0000_0000_0000, 64, false)),
        ("BI", Const::int(0x406F_E000_0000_0000, 64, false)),
        ("BX", Const::int(0, 64, false)),
        // `4'bx010` reads 2.
        ("BXN", Const::int(0x4000_0000_0000_0000, 64, false)),
        ("BL", Const::int(0, 32, false)),
    ] {
        assert_eq!(top_parameter(&found, name), Some(expected), "top.{name}");
    }
    for (name, bound) in [("w", (7, 0)), ("wide", (1, 0))] {
        assert_eq!(
            found
                .design
                .r#type(
                    found
                        .design
                        .object(object(&found, &format!("top.{name}")))
                        .ty
                )
                .packed,
            vec![Dim::new(bound.0, bound.1)],
            "top.{name}"
        );
    }
    for name in ["u.V", "d.V"] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(16, 32, true)),
            "top.{name}"
        );
    }
    assert!(found.design.find("top.taken").is_some());
    assert!(found.design.find("top.skipped").is_none());

    // The same functions, read as Verilog-2005.
    let verilog = plain(concat!(
        "module top;\n",
        "  localparam real P = $pow(2, 3) + $floor(1.5) + $ceil(1.5) + $sqrt(9) + $exp(0);\n",
        "  localparam real Q = $ln(10) + $log10(10) + $hypot(3, 4) + $sin(0) + $cos(0) + $tan(0);\n",
        "  localparam real R = $asin(0) + $acos(1) + $atan(0) + $atan2(0, 1);\n",
        "  localparam real S = $sinh(0) + $cosh(0) + $tanh(0) + $asinh(0) + $acosh(1) + $atanh(0);\n",
        "  localparam real I = $itor(5), U = $itor(8'hx1), D = $bitstoreal(64'h4014000000000000);\n",
        "  localparam integer T = $rtoi(-7.5);\n",
        "  localparam [63:0] B = $realtobits(5.0);\n",
        "endmodule\n",
    ));
    assert!(verilog.diagnostics.is_empty(), "{}", verilog.render());
    for (name, expected) in [("P", 15.0), ("Q", 7.0 + 10f64.ln()), ("R", 0.0), ("S", 1.0)] {
        let value = real_parameter(&verilog, name);
        assert!(
            (value - expected).abs() <= 1e-9,
            "{name} is {value}, not {expected}"
        );
    }
    assert_eq!(real_parameter(&verilog, "I"), 5.0);
    assert_eq!(real_parameter(&verilog, "U"), 1.0);
    assert_eq!(real_parameter(&verilog, "D"), 5.0);
    assert_eq!(
        top_parameter(&verilog, "T"),
        Some(Const::int(-7i64 as u64, 32, true))
    );
    assert_eq!(
        top_parameter(&verilog, "B"),
        Some(Const::int(0x4014_0000_0000_0000, 64, false))
    );
}

/// `$bits` and the array query functions read the declared type of their
/// argument wherever elaboration reads a constant (IEEE 1800-2017 §20.6.2,
/// §20.7): a parameter initializer, a declaration range, a generate
/// condition, an instance override, a defparam value and a `$display` probe.
/// A name is read by its declared type, a net or a variable among them
/// (§11.2.1); a data type or a type parameter by its own; another integral
/// expression by its width. The unpacked dimensions come first and the
/// packed ones after, an integer type's implicit bit range included;
/// dimension 1 is the outermost, and a select of a name drops only the
/// dimensions it consumes. The values are those Verilator 5.054 gives.
#[test]
fn size_queries_read_the_declared_type_in_each_place_a_constant_expression_stands() {
    let found = systemverilog(concat!(
        "module inner #(parameter V = 1); endmodule\n",
        "module mid #(parameter W = 8)(input logic [9:0] port);\n",
        "  parameter type T = logic [3:0];\n",
        "  localparam [7:0] D = 8'h12;\n",
        "  localparam [0:7] U = 8'h12;\n",
        "  localparam signed [3:-4] S = 9'h1AB;\n",
        "  localparam int N = 5;\n",
        "  localparam integer G = 5;\n",
        "  localparam bit B = 1;\n",
        "  localparam int A[0:3] = '{1, 2, 3, 4};\n",
        "  localparam int AA[1:2][3:4] = '{'{1, 2}, '{3, 4}};\n",
        "  localparam logic [0:7] ASC = 8'h12;\n",
        "  localparam logic [0:7] AU[0:1] = '{8'h12, 8'h34};\n",
        "  localparam real RL = 2.5;\n",
        "  wire [7:0] n;\n",
        "  logic [4:0] v;\n",
        "  wire [W-1:0] wide;\n",
        "  wire [3:0] arr [0:2];\n",
        "  int i;\n",
        "  localparam SZ = $size(D), LF = $left(D), RT = $right(D), HI = $high(D), LO = $low(D), INC = $increment(D);\n",
        "  localparam DIM = $dimensions(D), UD = $unpacked_dimensions(D);\n",
        "  localparam SZU = $size(U), LFU = $left(U), RTU = $right(U), HIU = $high(U), LOU = $low(U), INCU = $increment(U);\n",
        "  localparam SZS = $size(S), LFS = $left(S), RTS = $right(S), HIS = $high(S), LOS = $low(S);\n",
        "  localparam SZN = $size(N), LFN = $left(N), DIMN = $dimensions(N), SZG = $size(G), LFG = $left(G);\n",
        "  localparam SZW = $size(W), LFW = $left(W);\n",
        "  localparam SZB = $size(B), LFB = $left(B);\n",
        "  localparam SZA = $size(A), LFA = $left(A), RTA = $right(A), HIA = $high(A), LOA = $low(A), INCA = $increment(A);\n",
        "  localparam DIMA = $dimensions(A), UDA = $unpacked_dimensions(A), SZA2 = $size(A, 2), LFA2 = $left(A, 2);\n",
        "  localparam SZAA = $size(AA), LFAA = $left(AA), SZAA2 = $size(AA, 2), LFAA2 = $left(AA, 2), RTAA2 = $right(AA, 2);\n",
        "  localparam SZAA3 = $size(AA, 3), DIMAA = $dimensions(AA), UDAA = $unpacked_dimensions(AA);\n",
        "  localparam SZT = $size(T), LFT = $left(T), RTT = $right(T), DIMT = $dimensions(T), UDT = $unpacked_dimensions(T);\n",
        "  localparam SZI = $size(int), LFI = $left(int), DIMI = $dimensions(int), SZL = $size(logic [5:0]), LFL = $left(logic [5:0]);\n",
        "  localparam SZE = $size(A[0]), LFE = $left(A[0]), SZA1 = $size(AA[1]), LFA1 = $left(AA[1]);\n",
        "  localparam SZA13 = $size(AA[1][3]), LFA13 = $left(AA[1][3]);\n",
        "  localparam SZP = $size(D[3:0]), LFP = $left(D[3:0]), SZB1 = $size(D[2]);\n",
        "  localparam SZLT = $size(8'h12), LFLT = $left(8'h12), SZ3 = $size(3), LF3 = $left(3), SZST = $size(\"AB\");\n",
        "  localparam SZR = $size(RL);\n",
        "  localparam SZEX = $size(D + 1), SZEX8 = $size(D + 8'd1);\n",
        "  localparam SZD1 = $size(D, 1), LFD1 = $left(D, 1), HID1 = $high(D, 1), INC1 = $increment(D, 1);\n",
        "  localparam LASC = $left(ASC), LPASC = $left((ASC)), IASC = $increment((ASC));\n",
        "  localparam LAU0 = $left(AU[0]), RAU1 = $right(AU[1]), DAU0 = $dimensions(AU[0]), UAU0 = $unpacked_dimensions(AU[0]);\n",
        "  localparam NB = $bits(n), VB = $bits(v), SEL = $bits(n[3:1]), CAT = $bits({n, v}), ARR = $bits(arr), ONE = $bits(arr[1]);\n",
        "  localparam WIDEB = $bits(wide), PORT_BITS = $bits(port), INT = $bits(i), TWICE = $bits(n) * 2, LATE = $bits(late_net);\n",
        "  localparam NSZ = $size(n), VSZ = $size(v), NLF = $left(n), NSSEL = $size(n [1:0]), VSSEL = $size(v[0]);\n",
        "  localparam ARRSZ = $size(arr), ARRDIM = $dimensions(arr), ARRUD = $unpacked_dimensions(arr), ARRLF = $left(arr);\n",
        "  localparam BITSI = $bits(int), BITSL = $bits(logic [5:0]), BITSLIT = $bits(128'h1), BITSWIDE = $bits(4097'b1);\n",
        "  localparam CBIG = $clog2(8) + $clog2(7) + $clog2(1), CPOW = $clog2(128'hffff_ffff_ffff_ffff_ffff_ffff_ffff_ffff);\n",
        "  localparam CABOVE = $clog2((256'h1 << 200) | 1), CZERO = $clog2(256'h0), CUNK = $clog2(128'hx);\n",
        "  wire [$size(D) - 1:0] w;\n",
        "  wire [$left(A):$right(A)] wu;\n",
        "  wire [$size(AA, 3) - 1:0] w3;\n",
        "  wire [$bits(n)-1:0] sized;\n",
        "  wire [$bits(arr)-1:0] arrayed;\n",
        "  wire [5:0] late_net;\n",
        "  if ($bits(v) == 5 && $size(D) == 8 && $left(D) == 7 && $unpacked_dimensions(D) == 0)\n",
        "    begin : taken\n",
        "      localparam N = $bits(n);\n",
        "    end else begin : skipped\n",
        "      localparam N = 0;\n",
        "    end\n",
        "  inner #($size(D) + $left(D)) u();\n",
        "  inner d();\n",
        "  defparam d.V = $size(A, 2);\n",
        "  localparam CIN = $clog2(D) + $clog2(7), CPAREN = $clog2((7));\n",
        "endmodule\n",
        "module top;\n",
        "  mid a();\n",
        "  mid #(12) b();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let param = |path: &str, expected: i64| {
        assert_eq!(
            value_of(&found, path),
            Some(Const::int(expected as u64, 32, true)),
            "{path}"
        );
    };
    for (name, expected) in [
        ("SZ", 8),
        ("LF", 7),
        ("RT", 0),
        ("HI", 7),
        ("LO", 0),
        ("INC", 1),
        ("DIM", 1),
        ("UD", 0),
        ("SZU", 8),
        ("LFU", 0),
        ("RTU", 7),
        ("HIU", 7),
        ("LOU", 0),
        ("INCU", -1),
        ("SZS", 8),
        ("LFS", 3),
        ("RTS", -4),
        ("HIS", 3),
        ("LOS", -4),
        ("SZN", 32),
        ("LFN", 31),
        ("DIMN", 1),
        ("SZG", 32),
        ("LFG", 31),
        ("SZW", 32),
        ("LFW", 31),
        // A type with no dimension is one element.
        ("SZB", 1),
        ("LFB", 0),
        ("SZA", 4),
        ("LFA", 0),
        ("RTA", 3),
        ("HIA", 3),
        ("LOA", 0),
        ("INCA", -1),
        ("DIMA", 2),
        ("UDA", 1),
        ("SZA2", 32),
        ("LFA2", 31),
        ("SZAA", 2),
        ("LFAA", 1),
        ("SZAA2", 2),
        ("LFAA2", 3),
        ("RTAA2", 4),
        ("SZAA3", 32),
        ("DIMAA", 3),
        ("UDAA", 2),
        ("SZT", 4),
        ("LFT", 3),
        ("RTT", 0),
        ("DIMT", 1),
        ("UDT", 0),
        ("SZI", 32),
        ("LFI", 31),
        ("DIMI", 1),
        ("SZL", 6),
        ("LFL", 5),
        ("SZE", 32),
        ("LFE", 31),
        ("SZA1", 2),
        ("LFA1", 3),
        ("SZA13", 32),
        ("LFA13", 31),
        ("SZP", 4),
        ("LFP", 3),
        ("SZB1", 1),
        ("SZLT", 8),
        ("LFLT", 7),
        ("SZ3", 32),
        ("LF3", 31),
        ("SZST", 16),
        ("SZR", 1),
        // The unsized `1` makes `D + 1` 32 bits wide.
        ("SZEX", 32),
        ("SZEX8", 8),
        ("SZD1", 8),
        ("LFD1", 7),
        ("HID1", 7),
        ("INC1", 1),
        // The declared bounds survive the parentheses, and an element
        // select drops only the unpacked dimension it consumes.
        ("LASC", 0),
        ("LPASC", 0),
        ("IASC", -1),
        ("LAU0", 0),
        ("RAU1", 7),
        ("DAU0", 1),
        ("UAU0", 0),
        // A net or a variable by its declared type.
        ("NB", 8),
        ("VB", 5),
        ("SEL", 3),
        ("CAT", 13),
        ("ARR", 12),
        ("ONE", 4),
        ("PORT_BITS", 10),
        ("INT", 32),
        ("TWICE", 16),
        ("LATE", 6),
        ("NSZ", 8),
        ("VSZ", 5),
        ("NLF", 7),
        ("NSSEL", 2),
        ("VSSEL", 1),
        ("ARRSZ", 3),
        ("ARRDIM", 2),
        ("ARRUD", 1),
        ("ARRLF", 0),
        ("BITSI", 32),
        ("BITSL", 6),
        ("BITSLIT", 128),
        ("BITSWIDE", 4097),
        ("CBIG", 6),
        ("CPOW", 128),
        ("CABOVE", 201),
        ("CZERO", 0),
        ("CIN", 8),
        ("CPAREN", 3),
    ] {
        for unit in ["a", "b"] {
            param(&format!("top.{unit}.{name}"), expected);
        }
    }
    assert_eq!(
        value_of(&found, "top.a.CUNK"),
        Some(Const::Int {
            value: Vec4::unknown(32),
            signed: true,
        })
    );
    for (unit, wide) in [("a", 8), ("b", 12)] {
        param(&format!("top.{unit}.WIDEB"), wide);
        param(&format!("top.{unit}.taken.N"), 8);
    }
    let width = |path: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, path)).ty)
            .width()
    };
    let packed = |path: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, path)).ty)
            .packed
            .clone()
    };
    for unit in ["a", "b"] {
        assert!(matches!(
            found.design.find(&format!("top.{unit}.taken")),
            Some(Found::Scope(_))
        ));
        assert!(found.design.find(&format!("top.{unit}.skipped")).is_none());
        assert_eq!(width(&format!("top.{unit}.sized")), Some(8));
        assert_eq!(width(&format!("top.{unit}.arrayed")), Some(12));
    }
    for (name, dims) in [("w", vec![Dim::new(7, 0)]), ("wu", vec![Dim::new(0, 3)])] {
        assert_eq!(packed(&format!("top.a.{name}")), dims, "{name}");
    }
    assert_eq!(width("top.a.w3"), Some(32));
    assert_eq!(
        value_of(&found, "top.a.u.V"),
        Some(Const::int(15, 32, true))
    );
    assert_eq!(
        value_of(&found, "top.a.d.V"),
        Some(Const::int(32, 32, true))
    );

    // The nearest declaration decides how a name is read.
    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter P = 3;\n",
        "  wire [7:0] n;\n",
        "  if (1) begin : b\n",
        "    wire [5:0] P;\n",
        "    localparam n = 3;\n",
        "    localparam BY_TYPE = $bits(P), BY_VALUE = $bits(n);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        value_of(&found, "top.b.BY_TYPE"),
        Some(Const::int(6, 32, true))
    );
    assert_eq!(
        value_of(&found, "top.b.BY_VALUE"),
        Some(Const::int(32, 32, true))
    );
}

/// A string has no dimension of its type (IEEE 1800-2017 §20.7). A string
/// value stands as the packed constant of its characters, one byte each and
/// one NUL byte for none (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9),
/// which is how Icarus Verilog 13.0 reads it in the array query functions:
/// `$size` 24 and `$left` 23 for `"abc"`. Verilator 5.054 answers 24 to
/// each query of it and 0 for a string of no character;
/// `docs/elaboration-coverage.md` records the disagreement. The reading
/// holds in a parameter initializer and in a declaration range alike, and
/// an element of an unpacked array of strings reads that element's bytes.
#[test]
fn array_queries_of_a_string_read_its_bytes_as_icarus_reads_it() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam string S = \"abc\", E = \"\";\n",
        "  localparam string SA[2] = '{\"ab\", \"cdef\"};\n",
        "  localparam int SZ = $size(S), LF = $left(S), RT = $right(S), HI = $high(S), LO = $low(S);\n",
        "  localparam int INC = $increment(S), DIM = $dimensions(S), UD = $unpacked_dimensions(S);\n",
        "  localparam int ESZ = $size(E), ELF = $left(E), EDIM = $dimensions(E);\n",
        "  localparam int ASZ = $size(SA), ALF = $left(SA), AUD = $unpacked_dimensions(SA), ADIM = $dimensions(SA);\n",
        "  localparam int A0 = $size(SA[0]), A1 = $size(SA[1]), A1L = $left(SA[1]), A1D = $dimensions(SA[1]);\n",
        "  localparam int LIT = $size(\"AB\"), LITL = $left(\"AB\"), LITR = $right((\"AB\")), ONE = $size(S[1]);\n",
        "  function automatic int string_size(input string s); return $size(s); endfunction\n",
        "  function automatic int string_left(input string s); return $left(s); endfunction\n",
        "  localparam int F = string_size(S), FE = string_size(E), FL = string_left(S), FA = string_size(SA[1]);\n",
        "  wire [$size(S) - 1:0] w;\n",
        "  wire [$left(SA[1]):0] v;\n",
        "  wire [$size(E) - 1:0] e;\n",
        "  wire [$unpacked_dimensions(SA):0] u;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("SZ", 24),
        ("LF", 23),
        ("RT", 0),
        ("HI", 23),
        ("LO", 0),
        ("INC", 1),
        ("DIM", 1),
        ("UD", 0),
        // A string of no character is one NUL byte.
        ("ESZ", 8),
        ("ELF", 7),
        ("EDIM", 1),
        // An array of strings counts its unpacked dimension, and its
        // element's bytes after it.
        ("ASZ", 2),
        ("ALF", 0),
        ("AUD", 1),
        ("ADIM", 2),
        ("A0", 16),
        ("A1", 32),
        ("A1L", 31),
        ("A1D", 1),
        ("LIT", 16),
        ("LITL", 15),
        ("LITR", 0),
        // A character of a string is a byte.
        ("ONE", 8),
        ("F", 24),
        ("FE", 8),
        ("FL", 23),
        ("FA", 32),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(expected, 32, true)),
            "{name}"
        );
    }
    let packed = |name: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, name)).ty)
            .packed
            .clone()
    };
    assert_eq!(packed("top.w"), vec![Dim::new(23, 0)]);
    assert_eq!(packed("top.v"), vec![Dim::new(31, 0)]);
    assert_eq!(packed("top.e"), vec![Dim::new(7, 0)]);
    assert_eq!(packed("top.u"), vec![Dim::new(1, 0)]);
}

/// `$bits` counts the bits of a fixed-size bit-stream type (IEEE 1800-2017
/// §20.6.2): an unpacked array's elements all together, and the characters
/// of a string value, 8 for each and 0 for none (§6.16). A type parameter
/// written with a packed dimension is a packed array of it (A.2.2.1,
/// §7.4.1), as Verilator 5.054 reads `$bits(T [1:0])` for `logic [3:0]`: 8.
/// A range after an integer atom type writes no type (Annex A.2.2.1), which
/// Verilator 5.054 rejects; so does each place a constant expression is
/// read.
#[test]
fn bits_counts_an_array_a_string_and_a_type_parameter_with_a_dimension() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter type T = logic [3:0];\n",
        "  localparam int A[4] = '{1, 2, 3, 4};\n",
        "  localparam string S = \"abc\", E = \"\";\n",
        "  localparam AR = $bits(A), SR = $bits(S), ER = $bits(E);\n",
        "  localparam TR = $bits(T [1:0]), TS = $size(T [1:0]), TL = $left(T [1:0]), TRT = $right(T [1:0]);\n",
        "  localparam TD = $dimensions(T [1:0]), TU = $unpacked_dimensions(T [1:0]);\n",
        "  wire [$bits(A)-1:0] wa;\n",
        "  wire [$bits(T [1:0])-1:0] wt;\n",
        "  wire [$bits(S)-1:0] ws;\n",
        "  function automatic int f(input string s); return $bits(s); endfunction\n",
        "  function automatic int g(); return $bits(T [1:0]) * 10 + $size(T [1:0]); endfunction\n",
        "  localparam FS = f(S), FE = f(E), FG = g();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("AR", 128),
        ("SR", 24),
        ("ER", 0),
        ("TR", 8),
        ("TS", 2),
        ("TL", 1),
        ("TRT", 0),
        ("TD", 2),
        ("TU", 0),
        ("FS", 24),
        ("FE", 0),
        ("FG", 82),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(expected, 32, true)),
            "{name}"
        );
    }
    let width = |name: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, name)).ty)
            .width()
    };
    assert_eq!(width("top.wa"), Some(128));
    assert_eq!(width("top.wt"), Some(8));
    assert_eq!(width("top.ws"), Some(24));

    // A range after an integer atom type is rejected in a parameter
    // initializer and in a constant function alike.
    for (declarations, call) in [
        ("", "$bits(int [3:0])"),
        ("", "$size(int [1:0])"),
        (
            "function automatic int f(); return $bits(int [3:0]); endfunction\n",
            "f()",
        ),
        (
            "function automatic int f(); return $size(int [1:0]); endfunction\n",
            "f()",
        ),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  {declarations}localparam Q = {call};\nendmodule\n"
        ));
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| error.contains("`int` takes no range")),
            "{call}: {}",
            found.render()
        );
    }
}

/// `$bits`, `$clog2` and the array query functions take positional
/// arguments alone (IEEE 1800-2017 Annex A.8.2): Icarus Verilog 13.0 reports
/// `` The system function `$size` has no argument called `v`. `` and
/// Verilator 5.054 a syntax error. The typing layer read a named argument
/// silently (#523); it refuses one in a parameter initializer, in a constant
/// function, in a branch a known condition leaves and in a `$display` probe,
/// as it refuses an omitted argument, a `with` clause and a longer callee.
#[test]
fn size_queries_refuse_a_named_argument_in_each_scope() {
    for (call, reason) in [
        ("$clog2(.x(1))", "`$clog2` takes no named argument"),
        ("$bits(.x(1))", "`$bits` takes no named argument"),
        ("$size(.x(1))", "`$size` takes no named argument"),
        ("$size(D, .d(1))", "`$size` takes no named argument"),
        (
            "$dimensions(.x(D))",
            "`$dimensions` takes no named argument",
        ),
        ("$bits(D,)", "`$bits` takes one argument"),
        ("$bits(,)", "`$bits` takes one argument"),
        ("$clog2(D,)", "`$clog2` takes one argument"),
        ("$size(D,)", "`$size` takes one or two arguments"),
        ("$size(,)", "`$size` takes one or two arguments"),
        (
            "$size(D) with (0)",
            "`$size` does not accept a `with` clause",
        ),
        (
            "$bits(D) with (0)",
            "`$bits` does not accept a `with` clause",
        ),
        (
            "$size.extra(D)",
            "`$size` requires a bare system function identifier",
        ),
        (
            "$bits.extra(D)",
            "`$bits` requires a bare system function identifier",
        ),
    ] {
        // A callee of several names is a hierarchical name inside a
        // constant function, reported as one there.
        let in_function = call
            .contains(".extra")
            .then_some("a constant function shall not read a hierarchical name");
        for (body, place, expected) in [
            (format!("localparam Q = {call};"), "an initializer", reason),
            (
                format!(
                    "function automatic int f(); return {call}; endfunction\n  localparam Q = f();"
                ),
                "a constant function",
                in_function.unwrap_or(reason),
            ),
            (
                format!("localparam Q = 1 ? 7 : {call};"),
                "an untaken branch",
                reason,
            ),
            (
                format!("wire [{call} - 1:0] w;"),
                "a declaration range",
                reason,
            ),
        ] {
            let found = systemverilog(&format!(
                "module top;\n  localparam [7:0] D = 8'h12;\n  {body}\nendmodule\n"
            ));
            assert!(
                problems(&found, Severity::Error)
                    .iter()
                    .any(|error| error.contains(expected)),
                "{call} in {place}: {}",
                found.render()
            );
        }
        let probe = format!(
            r#"module top; localparam [7:0] D = 8'h12; initial $display("%m %0d", {call}); endmodule"#
        );
        assert!(
            block_probe(&probe).unwrap_err().contains(reason),
            "{call} in a probe"
        );
    }
    // The one that parses: the report is at the named argument.
    let found = systemverilog("module top; localparam Q = $clog2(.x(1)); endmodule");
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:1:35: `$clog2` takes no named argument"]
    );
}

/// An unsized decimal is 32 signed bits whatever its value (IEEE 1364-2005
/// §5.4.1, Table 5-22), so `$clog2(4294967296)` counts the bits of 0 and
/// gives 0 (§17.11), in a constant function as in a parameter initializer,
/// which `elab::plan::tests::an_unsized_decimal_literal_is_32_signed_bits_whatever_its_value`
/// holds. A real is rounded first and counted at any magnitude, and a NaN
/// and an infinity name no integer (§4.8.2), in both places alike; the
/// unknown count is returned through an `integer`, since an `int` holds no
/// unknown bit (§6.11.2).
#[test]
fn clog2_gives_one_value_in_a_parameter_and_in_a_constant_function() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam E = $clog2(4294967296), A = $clog2(1e40), B = $clog2(2.5), S = $clog2(-2.5);\n",
        "  localparam real NAN = 0.0/0.0, INF = 1.0/0.0;\n",
        "  localparam N = $clog2(NAN), I = $clog2(INF);\n",
        "  function automatic int f(); return $clog2(4294967296); endfunction\n",
        "  function automatic int fa(); return $clog2(1e40); endfunction\n",
        "  function automatic int fb(); return $clog2(2.5); endfunction\n",
        "  function automatic int fs(); return $clog2(-2.5); endfunction\n",
        // An `int` holds no unknown bit (§6.11.2): the unknown result is
        // returned through an `integer`.
        "  function automatic integer fn(); return $clog2(NAN); endfunction\n",
        "  function automatic integer fi(); return $clog2(INF); endfunction\n",
        "  localparam FE = f(), FA = fa(), FB = fb(), FS = fs(), FN = fn(), FI = fi();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let unknown = || Const::Int {
        value: Vec4::unknown(32),
        signed: true,
    };
    for (name, expected) in [
        ("E", Const::int(0, 32, true)),
        ("A", Const::int(133, 32, true)),
        ("B", Const::int(2, 32, true)),
        ("S", Const::int(0, 32, true)),
        ("N", unknown()),
        ("I", unknown()),
        ("FE", Const::int(0, 32, true)),
        ("FA", Const::int(133, 32, true)),
        ("FB", Const::int(2, 32, true)),
        ("FS", Const::int(0, 32, true)),
        ("FN", unknown()),
        ("FI", unknown()),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(expected),
            "{name}: {:?}",
            top_parameter(&found, name)
        );
    }
}

/// The constant system functions take the arguments the standard gives
/// them. Icarus Verilog 13.0 and Verilator 5.054 refuse another number of
/// arguments, a named argument, and an argument of another kind: each is an
/// error at the call or at the argument. A mathematical function and
/// `$rtoi` with `$realtobits` take a number, `$itor` an integer (IEEE
/// 1364-2005 §17.4, §17.11; IEEE 1800-2017 §20.4, §20.8), and a string is
/// neither (§6.16); Verilator 5.054 refuses the string where Icarus Verilog
/// 13.0 reads its bytes, and reads `$itor(R)` not at all, where Icarus
/// Verilog rounds it. A dimension shall be a positive constant within the
/// type's dimensions (IEEE 1800-2017 §20.7), which Icarus Verilog 13.0
/// cannot answer and Verilator 5.054 answers as it does dimension 1; each
/// is an error where it is written. The array query functions are of IEEE
/// 1800 alone, and in Verilog-2005 they are an error.
#[test]
fn the_constant_system_functions_report_invalid_calls_at_the_source() {
    let source = |declarations: &str, call: &str| {
        format!("module top;\n  {declarations}\n  localparam X = {call};\nendmodule\n")
    };
    const NUMBER: &str = "needs an integral or a real argument";
    const INTEGER: &str = "needs an integral argument";
    const DIMENSION: &str = "the dimension shall be a positive constant";
    let vector = "localparam [7:0] D = 8'h12;";
    let typed = "localparam type T = int;";
    let array = "localparam int M[2] = '{1, 2};";
    let string = "localparam string S = \"ab\";";
    let real = "localparam real R = 1.5;";
    for (declarations, call, column, message) in [
        ("", "$ln()", 18, "`$ln` takes one argument".to_owned()),
        ("", "$ln(1, 2)", 18, "`$ln` takes one argument".to_owned()),
        ("", "$ln(,)", 18, "`$ln` takes one argument".to_owned()),
        ("", "$ln(1,)", 18, "`$ln` takes one argument".to_owned()),
        ("", "$pow(2)", 18, "`$pow` takes two arguments".to_owned()),
        (
            "",
            "$pow(2, 3, 4)",
            18,
            "`$pow` takes two arguments".to_owned(),
        ),
        (
            "",
            "$pow(.x(2), .y(3))",
            23,
            "`$pow` takes no named argument".to_owned(),
        ),
        (
            "",
            "$ln(.x(1.0))",
            22,
            "`$ln` takes no named argument".to_owned(),
        ),
        (
            "",
            "$itor(.x(1))",
            24,
            "`$itor` takes no named argument".to_owned(),
        ),
        (
            typed,
            "$ln(int)",
            22,
            format!("`$ln` {NUMBER}, and this is a type"),
        ),
        (
            typed,
            "$ln(T)",
            22,
            format!("`$ln` {NUMBER}, and this is a type"),
        ),
        (
            array,
            "$sqrt(M)",
            24,
            format!("`$sqrt` {NUMBER}, and this is a int $ [0:1]"),
        ),
        // A string is no number (IEEE 1800-2017 §20.4, §20.8, §6.16).
        (
            string,
            "$ln(S)",
            22,
            format!("`$ln` {NUMBER}, and this is a string"),
        ),
        (
            string,
            "$itor(S)",
            24,
            format!("`$itor` {INTEGER}, and this is a string"),
        ),
        (
            string,
            "$rtoi(S)",
            24,
            format!("`$rtoi` {NUMBER}, and this is a string"),
        ),
        (
            string,
            "$realtobits(S)",
            30,
            format!("`$realtobits` {NUMBER}, and this is a string"),
        ),
        (
            string,
            "$bitstoreal(S)",
            30,
            format!("`$bitstoreal` {INTEGER}, and this is a string"),
        ),
        // `$itor` takes an integer (IEEE 1364-2005 §17.4).
        (
            real,
            "$itor(R)",
            24,
            format!("`$itor` {INTEGER}, and this is a real"),
        ),
        (
            real,
            "$bitstoreal(R)",
            30,
            format!("`$bitstoreal` {INTEGER}, and this is a real"),
        ),
        (
            typed,
            "$bitstoreal(T)",
            30,
            format!("`$bitstoreal` {INTEGER}, and this is a type"),
        ),
        (
            typed,
            "$itor(int)",
            24,
            format!("`$itor` {INTEGER}, and this is a type"),
        ),
        (
            typed,
            "$itor(T)",
            24,
            format!("`$itor` {INTEGER}, and this is a type"),
        ),
        (
            array,
            "$itor(M)",
            24,
            format!("`$itor` {INTEGER}, and this is a int $ [0:1]"),
        ),
        (
            array,
            "$rtoi(M)",
            24,
            format!("`$rtoi` {NUMBER}, and this is a int $ [0:1]"),
        ),
        (
            typed,
            "$rtoi(T)",
            24,
            format!("`$rtoi` {NUMBER}, and this is a type"),
        ),
        (
            typed,
            "$realtobits(T)",
            30,
            format!("`$realtobits` {NUMBER}, and this is a type"),
        ),
        (
            vector,
            "$size()",
            18,
            "`$size` takes one or two arguments".to_owned(),
        ),
        (
            vector,
            "$size(D, 1, 2)",
            18,
            "`$size` takes one or two arguments".to_owned(),
        ),
        (
            vector,
            "$size(D,)",
            18,
            "`$size` takes one or two arguments".to_owned(),
        ),
        (
            vector,
            "$size(.v(D))",
            24,
            "`$size` takes no named argument".to_owned(),
        ),
        (vector, "$size(D, 0)", 27, DIMENSION.to_owned()),
        (vector, "$size(D, -1)", 27, DIMENSION.to_owned()),
        (vector, "$size(D, 4'bx)", 27, DIMENSION.to_owned()),
        (vector, "$size(D, 2.0)", 27, DIMENSION.to_owned()),
        (
            vector,
            "$left(D, 2)",
            24,
            "`logic [7:0]` has 1 dimension, not 2".to_owned(),
        ),
        (
            "localparam int A[0:1] = '{1, 2};",
            "$right(A, 4)",
            25,
            "`int $ [0:1]` has 2 dimensions, not 4".to_owned(),
        ),
        (
            "localparam real R = 1.5;",
            "$size(R, 1)",
            24,
            "`real` has 0 dimensions, not 1".to_owned(),
        ),
    ] {
        let found = systemverilog(&source(declarations, call));
        assert_eq!(
            problems(&found, Severity::Error),
            [format!("top.sv:3:{column}: {message}")],
            "{call}: {}",
            found.render()
        );
        assert_eq!(found.diagnostics[0].code, Code::Parameter, "{call}");
    }

    // The array query functions are of IEEE 1800 alone.
    let verilog = plain(concat!(
        "module top;\n",
        "  localparam [7:0] D = 8'h12;\n",
        "  localparam S = $size(D), L = $left(D);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&verilog, Severity::Error),
        [
            "top.v:3:18: `$size` requires SystemVerilog",
            "top.v:3:32: `$left` requires SystemVerilog",
        ],
        "{}",
        verilog.render()
    );
}

/// A signed operand wider than 128 bits keeps its sign where a constant
/// expression makes it a real: `-1` at 128 and at 129 bits reads `-1.0`,
/// as Icarus Verilog 13.0 reads it.
#[test]
fn a_wide_signed_operand_keeps_its_sign_as_a_real() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam signed [127:0] N = -1;\n",
        "  localparam signed [128:0] W = -1;\n",
        "  localparam signed [128:0] M = -(129'sd1 << 100);\n",
        "  localparam signed [128:0] P = 129'sd1 << 100;\n",
        "  localparam real A = $floor(N), B = $itor(W), C = $floor(W), D = $itor(M), E = $itor(P);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let two_100 = 2f64.powi(100);
    for (name, expected) in [
        ("A", -1.0),
        ("B", -1.0),
        ("C", -1.0),
        ("D", -two_100),
        ("E", two_100),
    ] {
        assert_eq!(real_parameter(&found, name), expected, "top.{name}");
    }
}

/// The array queries read a string parameter by its bytes in an
/// initializer and in a declaration range alike, and an array of strings
/// counts its own unpacked dimensions once.
#[test]
fn array_queries_of_a_string_parameter_agree_across_contexts() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam string S = \"ab\";\n",
        "  localparam string T[0:1] = '{\"ab\", \"cd\"};\n",
        "  localparam int N = $size(S), U = $unpacked_dimensions(T);\n",
        "  wire [$size(S) - 1:0] w;\n",
        "  wire [$unpacked_dimensions(T):0] v;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "N"), Some(Const::int(16, 32, true)));
    assert_eq!(top_parameter(&found, "U"), Some(Const::int(1, 32, true)));
    let packed = |name: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, name)).ty)
            .packed
            .clone()
    };
    assert_eq!(packed("top.w"), vec![Dim::new(15, 0)]);
    assert_eq!(packed("top.v"), vec![Dim::new(1, 0)]);
}

#[test]
fn casts_and_sign_functions_keep_the_byte_bounds_of_strings() {
    let found = systemverilog(
        r#"module top;
            localparam string S = "AB", E = "";
            localparam string T[0:1] = '{"a", "abcd"};
            wire [$size(S):0] direct_size;
            wire [int'($size(S)):0] cast_size;
            wire [$unsigned($size(S)):0] unsigned_size;
            wire [$signed($left(S)):0] signed_left;
            wire [$bits($size(S)'(1)):0] cast_width;
            wire [int'($size(E, 1)):0] empty_size;
            wire [int'($size(T[1])):0] element_size;
            wire [int'($size(T, 2)):0] array_element_size;
            wire [int'($dimensions(T)):0] array_dimensions;
        endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, left) in [
        ("direct_size", 16),
        ("cast_size", 16),
        ("unsigned_size", 16),
        ("signed_left", 15),
        ("cast_width", 16),
        ("empty_size", 8),
        ("element_size", 32),
        ("array_element_size", 8),
        ("array_dimensions", 2),
    ] {
        let wire = found.design.object(object(&found, &format!("top.{name}")));
        assert_eq!(
            found.design.r#type(wire.ty).packed,
            [Dim::new(left, 0)],
            "{name}"
        );
    }
}

/// A string constant supplies a packed byte range (§2.6.1 of IEEE 1364-2005)
/// in a selected arm just as it does in a bare query.
#[test]
fn conditionals_keep_the_packed_dimensions_of_string_values() {
    let mut source = String::from(
        r#"module top;
           localparam string S = "abc", E = "";
           localparam string T[0:1] = '{"a", "abcd"};
           function automatic int recurse(input int n);
             if (n == 0) return 1;
             return recurse(n - 1);
           endfunction
           localparam int SKIPPED = 1 ? 42 : $size(recurse(100) ? S : E);
           localparam int RANK = 1 ? $dimensions(recurse(100) ? S : E) : 0;
        "#,
    );
    let cases = [
        ("$size(S)", 24),
        ("$left(S)", 23),
        ("$high(S)", 23),
        ("$right(S)", 0),
        ("$low(S)", 0),
        ("$increment(S)", 1),
        ("$dimensions(S)", 1),
        ("$unpacked_dimensions(S)", 0),
        ("$size(E, 1)", 8),
        ("$size(T[1])", 32),
        ("$size(T, 2)", 8),
        ("$dimensions(T)", 2),
        ("$unpacked_dimensions(T)", 1),
    ];
    for (index, (query, _)) in cases.iter().enumerate() {
        source.push_str(&format!(
            "localparam int B{index} = {query}, L{index} = 1 ? {query} : 0, R{index} = 0 ? 0 : {query};\n"
        ));
    }
    source.push_str("endmodule");
    let found = systemverilog(&source);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        top_parameter(&found, "SKIPPED"),
        Some(Const::int(42, 32, true))
    );
    assert_eq!(top_parameter(&found, "RANK"), Some(Const::int(1, 32, true)));
    for (index, (query, expected)) in cases.iter().enumerate() {
        for prefix in ["B", "L", "R"] {
            let name = format!("{prefix}{index}");
            assert_eq!(
                top_parameter(&found, &name),
                Some(Const::int(*expected, 32, true)),
                "{name}: {query}"
            );
        }
    }
}

/// A system function call with a dimension number for a count, a `with`
/// clause, a longer callee, a select on the callee or a trailing comma is
/// rejected at the call.
#[test]
fn malformed_constant_system_function_calls_are_rejected() {
    for (call, reason) in [
        ("$dimensions(D, 1)", "takes one argument"),
        ("$unpacked_dimensions(D, 1)", "takes one argument"),
        ("$sqrt(4) with (1)", "does not accept a `with` clause"),
        (
            "$sqrt.extra(4)",
            "requires a bare system function identifier",
        ),
        (
            "$rtoi[0](3.9)",
            "requires a bare system function identifier",
        ),
        ("$bits(int,)", "$bits"),
        ("$bits(int, 8'hff)", "takes one argument"),
        ("$bits(8'hff, int)", "takes one argument"),
        (
            "$bits.extra(int)",
            "requires a bare system function identifier",
        ),
        (
            "$bits[0](int)",
            "requires a bare system function identifier",
        ),
        ("$bits(int) with (0)", "does not accept a `with` clause"),
    ] {
        let found = systemverilog(&format!(
            "module top; localparam [7:0] D = 8'h12; localparam Q = {call}; endmodule"
        ));
        assert!(
            found
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(reason)),
            "{call}: {}",
            found.render()
        );
    }
}

/// A select of an array of strings reads the width of the string it
/// selects, in a declaration range and in an initializer alike.
#[test]
fn array_query_of_a_selected_string_reads_that_string() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam string T[0:1] = '{\"a\", \"abcd\"};\n",
        "  localparam int N0 = $size(T[0]), N1 = $size(T[1]);\n",
        "  wire [$size(T[1]) - 1:0] w;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "N0"), Some(Const::int(8, 32, true)));
    assert_eq!(top_parameter(&found, "N1"), Some(Const::int(32, 32, true)));
    let packed = found
        .design
        .r#type(found.design.object(object(&found, "top.w")).ty)
        .packed
        .clone();
    assert_eq!(packed, vec![Dim::new(31, 0)]);
}

/// An array query gives an `int` whatever the declared bounds, also in an
/// inferred parameter.
#[test]
fn array_query_of_large_bounds_keeps_the_int_type() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam logic [64'd4294967303:64'd4294967296] A = 8'h12;\n",
        "  localparam L = $left(A), R = $right(A);\n",
        "  localparam int BL = $bits(L), BR = $bits(R);\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "L"), Some(Const::int(7, 32, true)));
    assert_eq!(top_parameter(&found, "R"), Some(Const::int(0, 32, true)));
    assert_eq!(top_parameter(&found, "BL"), Some(Const::int(32, 32, true)));
    assert_eq!(top_parameter(&found, "BR"), Some(Const::int(32, 32, true)));
}

/// An untyped parameter keeps the state of its value's type, so a select
/// past its end reads `0` for a two-state value in a parameter and in a
/// declaration range alike (IEEE 1800-2017 §6.20.2, §11.5.1).
#[test]
fn an_inferred_parameter_has_one_state_in_a_parameter_and_a_declaration_range() {
    let found = systemverilog(
        "module top;
           localparam bit [7:0] A = 8'h5a, B = 8'ha5;
           localparam P = A + B;
           localparam Q = (P[9] === 1'b0) ? 7 : 3;
           wire [((P[9] === 1'b0) ? 7 : 3):0] direct;
           wire [Q:0] indirect;
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["direct", "indirect"] {
        assert_eq!(
            found
                .design
                .r#type(
                    found
                        .design
                        .object(object(&found, &format!("top.{name}")))
                        .ty
                )
                .packed,
            vec![Dim::new(7, 0)],
            "{name}"
        );
    }
}

#[test]
fn an_untaken_constant_call_types_the_expressions_of_the_bodies_it_references() {
    for (body, message) in [
        ("return $clog2(8, 2);", "clog2"),
        ("return 1.5 & 1;", "integral"),
    ] {
        let found = systemverilog(&format!(
            "module top;
               function automatic int f(); {body} endfunction
               localparam Q = 1 ? 42 : f();
             endmodule"
        ));
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| error.contains(message)),
            "{body}: {}",
            found.render()
        );
    }
    // A valid body, recursive and with locals, still elaborates.
    let found = systemverilog(
        "module top;
           function automatic int f(input int n);
             int k = n + 1;
             if (n == 0) return $clog2(8);
             return k + f(n - 1);
           endfunction
           localparam Q = 1 ? 42 : f(3);
         endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "Q"), Some(Const::int(42, 32, true)));

    // A loop or block local can be the entire expression in a step,
    // selector, or condition.
    for (body, expected) in [
        (
            "int acc = 0; for (int i = 0; i < 3; i++) acc += i; return acc;",
            3,
        ),
        (
            "for (int i = 0; i < 1;) case (i)
               0: return 7; default: return 8;
             endcase
             return 9;",
            7,
        ),
        ("begin int j = 1; while (j) return 5; end return 0;", 5),
    ] {
        let found = systemverilog(&format!(
            "module top;
               function automatic int f(); {body} endfunction
               localparam Q = 1 ? 42 : f();
               localparam R = f();
             endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{body}: {}", found.render());
        assert_eq!(top_parameter(&found, "Q"), Some(Const::int(42, 32, true)));
        assert_eq!(
            top_parameter(&found, "R"),
            Some(Const::int(expected, 32, true))
        );
    }
}

#[test]
fn array_queries_read_fixed_function_return_shapes_without_running_them() {
    let found = systemverilog(
        r#"module top;
      function automatic logic [31:0] tally(input integer n);
        if (n == 0) return 0;
        return 1 + tally(n - 1);
      endfunction
      localparam int S = $size(tally(70)), L = $left(tally(70)), D = $dimensions(tally(70));
      localparam int R = $right(tally(70)), H = $high(tally(70)), LO = $low(tally(70));
      localparam int I = $increment(tally(70)), U = $unpacked_dimensions(tally(70));
      wire [$size(tally(70))-1:0] w;
      localparam string T[0:1] = '{"a", "abcd"};
      localparam int SELECTED = $size(T[tally(1)]);
      localparam int CHOSEN = $size(tally(1) ? T[1] : T[0]);
      localparam string A[1:2][1:2] = '{'{"a", "b"}, '{"c", "abcd"}};
      localparam int NESTED = $size(A[tally(2)][tally(2)]);
    endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("S", 32),
        ("L", 31),
        ("D", 1),
        ("R", 0),
        ("H", 31),
        ("LO", 0),
        ("I", 1),
        ("U", 0),
        ("SELECTED", 32),
        ("CHOSEN", 32),
        ("NESTED", 32),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(expected, 32, true)),
            "{name}"
        );
    }
    assert_eq!(
        found
            .design
            .r#type(found.design.object(object(&found, "top.w")).ty)
            .packed,
        vec![Dim::new(31, 0)]
    );
    let invalid = systemverilog(
        r#"module top;
      function automatic int f(input int n); return n; endfunction
      localparam Q = $size(f(1, 2));
    endmodule"#,
    );
    assert!(
        problems(&invalid, Severity::Error)
            .iter()
            .any(|error| error.contains("takes at most 1 argument")),
        "{}",
        invalid.render()
    );
}

/// A call and a cast to a type read the declared dimensions of that type,
/// not those of the flattened value (IEEE 1800-2017 §20.7), and a lookup of
/// them does not run the function.
#[test]
fn array_queries_keep_the_declared_bounds_of_returns_and_casts() {
    let found = systemverilog(
        r#"module top;
      parameter type pair_t = logic [3:2][2:5];
      function automatic logic [2:9] asc(input int n); return n; endfunction
      function automatic logic [3:2][2:5] two(input int n); return '0; endfunction
      function automatic int left_of(input int n); return $left(asc(n)); endfunction
      localparam int OUTER = $left(asc(1)), INNER = left_of(1);
      localparam int CD = $dimensions(two(1)), CS = $size(two(1)), CL = $left(two(1), 2);
      localparam int KD = $dimensions(pair_t'(0)), KS = $size(pair_t'(0));
      wire [OUTER:INNER] w;
    endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("OUTER", 2),
        ("INNER", 2),
        ("CD", 2),
        ("CS", 2),
        ("CL", 2),
        ("KD", 2),
        ("KS", 2),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(expected, 32, true)),
            "{name}"
        );
    }
}

/// An array query of a net or variable can read a statically known
/// dimension in an initializer or in a constant function (§20.7).
#[test]
fn array_queries_of_objects_agree_inside_and_outside_conditionals() {
    for (declaration, dimension, expected) in [
        ("int a[4]", 2, 32),
        ("int a[]", 2, 32),
        ("wire [7:0] a", 1, 8),
    ] {
        for index in [dimension.to_string(), "dim()".to_owned()] {
            let dim_fn = if index == "dim()" {
                format!("function automatic int dim(); return {dimension}; endfunction")
            } else {
                String::new()
            };
            let found = systemverilog(&format!(
                "module top;
                   {declaration};
                   {dim_fn}
                   function automatic int bare_fn(); return $size(a, {index}); endfunction
                   function automatic int selected_fn(); return 1 ? $size(a, {index}) : 0; endfunction
                   localparam int BARE = $size(a, {index});
                   localparam int SELECTED = 1 ? $size(a, {index}) : 0;
                   localparam int BARE_FN = bare_fn(), SELECTED_FN = selected_fn();
                 endmodule"
            ));
            // The hierarchy reads the shape even when full design lowering
            // reports the dynamic array declaration as unsupported.
            assert!(
                found
                    .diagnostics
                    .iter()
                    .all(|d| d.section == Some(Section::DynamicArrays)),
                "{declaration}, $size(a, {index}): {}",
                found.render()
            );
            for name in ["BARE", "SELECTED", "BARE_FN", "SELECTED_FN"] {
                assert_eq!(
                    top_parameter(&found, name),
                    Some(Const::int(expected, 32, true)),
                    "{declaration}, {name}: $size(a, {index})"
                );
            }
        }
    }
}

#[test]
fn array_queries_of_objects_need_a_runtime_length_only_when_evaluated() {
    for (query, dim_fn) in [
        ("$size(a)", ""),
        (
            "$size(a, dim())",
            "function automatic int dim(); return 1; endfunction",
        ),
    ] {
        for expression in [query.to_owned(), format!("1 ? {query} : 0")] {
            let found = systemverilog(&format!(
                "module top; int a[];
                   {dim_fn}
                   localparam int P = {expression};
                 endmodule"
            ));
            assert_eq!(top_parameter(&found, "P"), None, "{expression}");
            let diagnostics: Vec<_> = found
                .diagnostics
                .iter()
                .filter(|d| d.section != Some(Section::DynamicArrays))
                .collect();
            let [error] = diagnostics.as_slice() else {
                panic!("{expression}: {}", found.render());
            };
            assert!(
                error.message.contains("is not constant"),
                "{}",
                found.render()
            );
            assert_eq!(found.design.sources().text(error.loc.unwrap()), Some("a"));
        }
        let found = systemverilog(&format!(
            "module top; int a[];
               {dim_fn}
               localparam int P = 1 ? 42 : {query};
             endmodule"
        ));
        assert!(
            found
                .diagnostics
                .iter()
                .all(|d| d.section == Some(Section::DynamicArrays)),
            "{}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "P"), Some(Const::int(42, 32, true)));
    }
}

/// The array queries need only the shape of a fixed-width expression (IEEE
/// 1800-2017 §20.7), even when a conditional is nested inside an operator.
#[test]
fn array_queries_read_a_fixed_width_conditional_without_running_it() {
    const TALLY: &str = "function automatic int tally(input int n);
        if (n == 0) return 0;
        return 1 + tally(n - 1);
      endfunction";
    let found = systemverilog(&format!(
        "module top; {TALLY}
           localparam N = $size(1 ? tally(64) : 0);
           localparam L = $left(1 ? tally(64) : 0), R = $right(1 ? tally(64) : 0);
           localparam Lo = $low(1 ? tally(64) : 0), Hi = $high(1 ? tally(64) : 0);
           localparam I = $increment(1 ? tally(64) : 0);
           localparam D = $dimensions(1 ? tally(64) : 0);
           localparam U = $unpacked_dimensions(1 ? tally(64) : 0);
           localparam Nested = $size(0 + (1 ? tally(64) : 0));
           localparam StaticDim = $size($size(0, 1 ? 1 : 2));
           localparam DeferredDim = $size($size(0, 1 ? tally(64) : 1));
         endmodule"
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("N", 32),
        ("L", 31),
        ("R", 0),
        ("Lo", 0),
        ("Hi", 31),
        ("I", 1),
        ("D", 1),
        ("U", 0),
        ("Nested", 32),
        ("StaticDim", 32),
        ("DeferredDim", 32),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(expected, 32, true)),
            "{name}"
        );
    }

    let found = systemverilog(&format!(
        "module top; {TALLY} localparam P = 0 + (1 ? tally(64) : 0); endmodule"
    ));
    assert_eq!(top_parameter(&found, "P"), None);
    assert!(
        problems(&found, Severity::Error)
            .iter()
            .any(|error| error.contains("deeper than 64 levels")),
        "{}",
        found.render()
    );
}

/// A dimension that is statically invalid is diagnosed in an untaken
/// branch as in a taken one (IEEE 1800-2017 §20.7).
#[test]
fn array_query_dimension_is_checked_in_an_untaken_branch() {
    for text in [
        "localparam [7:0] A = '1; localparam int X = 1 ? 4 : $size(A, 0);",
        "localparam [7:0] A = '1; localparam int X = 1 ? 4 : $size(A, 2);",
    ] {
        let found = systemverilog(&format!("module top;\n{text}\nendmodule\n"));
        assert!(
            !problems(&found, Severity::Error).is_empty(),
            "{text}: {}",
            found.render()
        );
    }
    let found = systemverilog(
        "module top;\n\
         localparam [7:0] A = '1;\n\
         localparam int X = 1 ? 4 : $size(A, 1);\n\
         endmodule\n",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
}

#[test]
fn array_queries_of_empty_strings_use_the_packed_string_width() {
    let found = systemverilog(
        r#"module top;
      localparam string S = "";
      localparam int N = $size(S), L = $size(""), G = $size(("")), B = $bits("");
      localparam string T[0:1] = '{"a", ""};
      localparam int E = $size(T[1]);
      wire [$size(S)-1:0] a;
      wire [$size("")-1:0] b;
    endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["N", "L", "G", "B", "E"] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::int(8, 32, true)),
            "{name}"
        );
    }
    for name in ["top.a", "top.b"] {
        assert_eq!(
            found
                .design
                .r#type(found.design.object(object(&found, name)).ty)
                .packed,
            vec![Dim::new(7, 0)],
            "{name}"
        );
    }
}

#[test]
fn an_instance_array_written_as_a_size_elaborates_from_zero() {
    // "[size] becomes the same as [0:size-1]" (IEEE 1800-2017 §7.4.2).
    let found = systemverilog(
        "module leaf; wire q; endmodule
module top;
  leaf sized[3](), descending[2:0]();
endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for path in [
        "top.sized[0]",
        "top.sized[2]",
        "top.descending[0]",
        "top.descending[2]",
    ] {
        assert!(found.design.find(path).is_some(), "{path}");
    }
    assert!(found.design.find("top.sized[3]").is_none());
    // A size that is not positive declares no element.
    let found = systemverilog(
        "module leaf; wire q; endmodule
module top; leaf none[0](); endmodule",
    );
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:2:22: an instance array whose size is not positive".to_owned()],
        "{}",
        found.render()
    );
}

#[test]
fn instance_array_size_shorthand_is_specific_to_systemverilog() {
    let source = concat!(
        "module leaf; endmodule\n",
        "module top; wire q, a;\n",
        "  leaf u[3](), v[2:0]();\n",
        "  buf b[3](q, a), c[2:0](q, a);\n",
        "endmodule"
    );
    for (found, shorthand) in [(plain(source), false), (systemverilog(source), true)] {
        let errors = problems(&found, Severity::Error);
        let missing_bounds: Vec<_> = errors
            .iter()
            .filter(|error| error.contains("an instance array without both its bounds"))
            .map(String::as_str)
            .collect();
        if shorthand {
            assert!(missing_bounds.is_empty(), "{}", found.render());
        } else {
            assert_eq!(
                missing_bounds,
                [
                    "top.v:3:9: an instance array without both its bounds",
                    "top.v:4:8: an instance array without both its bounds",
                ]
            );
        }
        for index in 0..3 {
            for name in ["u", "b"] {
                let path = format!("top.{name}[{index}]");
                assert_eq!(found.design.find(&path).is_some(), shorthand, "{path}");
            }
            for name in ["v", "c"] {
                let path = format!("top.{name}[{index}]");
                assert!(found.design.find(&path).is_some(), "{path}");
            }
        }
    }
}

/// The hierarchical name of the object an expression names.
fn named(found: &Elaborated, id: ExprId) -> String {
    match &expr(found, id).kind {
        Ref(object) => found.design.object_path(*object),
        kind => panic!("`{kind:?}` names no object"),
    }
}

/// The objects an expression names, in source order.
fn reads(found: &Elaborated, id: ExprId) -> Vec<iapyx::design::ObjectId> {
    let mut ids = Vec::new();
    expression(found, id, &mut ids);
    ids
}

/// The names a scope declares, in source order.
fn declared(found: &Elaborated, scope: iapyx::design::ScopeId) -> Vec<&str> {
    found
        .design
        .scope(scope)
        .objects
        .iter()
        .map(|id| found.design.object(*id).name.as_str())
        .collect()
}

/// A named block declares its variables and its events in a scope of its
/// own (IEEE 1364-2005 §9.8.1): the statements of the block name them, a
/// name of the block hides one of an enclosing scope, and the enclosing
/// scope does not see the names of the block.
#[test]
fn a_named_block_declares_its_variables_and_events_in_a_scope_of_its_own() {
    let found = plain(concat!(
        "module top;\n",
        "  reg [3:0] r;\n",
        "  integer i;\n",
        "  initial begin : blk\n",
        "    reg [7:0] r; integer n; real x; time t; event e;\n",
        "    r = 8'h12; n = i + 1; x = 1.5;\n",
        "    @(e) ;\n",
        "  end\n",
        "  initial r = 1;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    assert_eq!(names(&found, "top"), ["r", "i"]);
    let Some(Found::Scope(block)) = found.design.find("top.blk") else {
        panic!("no scope `top.blk`: {}", found.render());
    };
    assert_eq!(declared(&found, block), ["r", "n", "x", "t", "e"]);
    assert_eq!(found.design.scope_path(block), "top.blk");
    for (name, element, kind) in [
        ("r", Element::Logic, ObjKind::Var),
        ("n", Element::Integer, ObjKind::Var),
        ("x", Element::Real, ObjKind::Var),
        ("t", Element::Time, ObjKind::Var),
        ("e", Element::Event, ObjKind::Event),
    ] {
        let object = found
            .design
            .object(object(&found, &format!("top.blk.{name}")));
        assert_eq!(found.design.r#type(object.ty).element, element, "{name}");
        assert_eq!(object.kind, kind, "{name}");
    }
    let r = found.design.object(object(&found, "top.blk.r"));
    assert_eq!(found.design.r#type(r.ty).to_string(), "logic [7:0]");

    let (construct, body) = procedural(&found, "top", 0);
    assert_eq!(construct, Construct::Initial);
    let StmtKind::Block { name, stmts } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    assert_eq!(name.as_deref(), Some("blk"));
    assert_eq!(stmts.len(), 4);
    for (statement, target, read) in [
        (stmts[0], "top.blk.r", Vec::new()),
        (stmts[1], "top.blk.n", vec![object(&found, "top.i")]),
        (stmts[2], "top.blk.x", Vec::new()),
    ] {
        let StmtKind::Assign { lhs, rhs, .. } = &stmt(&found, statement).kind else {
            panic!("an assignment: {}", found.design.stmt_text(statement));
        };
        assert_eq!(named(&found, *lhs), target);
        assert_eq!(reads(&found, *rhs), read);
    }
    let StmtKind::Event { control, .. } = &stmt(&found, stmts[3]).kind else {
        panic!("an event control");
    };
    assert_eq!(named(&found, control.items[0].expr), "top.blk.e");
    let (_, later) = procedural(&found, "top", 1);
    let StmtKind::Assign { lhs, .. } = &stmt(&found, later).kind else {
        panic!("an assignment");
    };
    assert_eq!(named(&found, *lhs), "top.r");
}

/// The statements of a block statement of a design, each as Verilog
/// writes it.
fn statements_of(found: &Elaborated, body: StmtId) -> Vec<String> {
    match &stmt(found, body).kind {
        StmtKind::Block { stmts, .. } => {
            stmts.iter().map(|id| found.design.stmt_text(*id)).collect()
        }
        _ => vec![found.design.stmt_text(body)],
    }
}

/// A block inside a block declares in a scope of its own: its statements
/// name its own declaration first, and a name it does not declare is the
/// one of the nearest block that does.
#[test]
fn a_block_inside_a_block_declares_in_a_scope_of_its_own() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int v;\n",
        "  initial begin : outer\n",
        "    int v, w;\n",
        "    v = 1;\n",
        "    begin : inner\n",
        "      int v;\n",
        "      v = 3;\n",
        "      w = v + 1;\n",
        "    end\n",
        "  end\n",
        "  initial v = 9;\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let [outer_v, inner_v, module_v] =
        ["top.outer.v", "top.outer.inner.v", "top.v"].map(|path| object(&found, path));
    assert_eq!(
        found.design.scope_path(found.design.object(inner_v).scope),
        "top.outer.inner"
    );
    let targets = |found: &Elaborated, statement: StmtId| {
        let mut ids = Vec::new();
        references(found, statement, &mut ids);
        ids
    };
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    assert_eq!(targets(&found, stmts[0]), [outer_v]);
    let StmtKind::Block { stmts: inner, .. } = &stmt(&found, stmts[1]).kind else {
        panic!("a sequential block");
    };
    assert_eq!(targets(&found, inner[0]), [inner_v]);
    assert_eq!(
        targets(&found, inner[1]),
        [object(&found, "top.outer.w"), inner_v]
    );
    let (_, later) = procedural(&found, "top", 1);
    assert_eq!(targets(&found, later), [module_v]);
}

/// A declaration assignment inside a block initializes a variable of the
/// block's scope before the processes start, as one at the module level
/// does (docs/specs/scheduling.md §S4). The assignment is a process of its
/// own in the block's scope; the statements of the block do not repeat it.
#[test]
fn a_declaration_assignment_inside_a_block_initializes_the_block_variable() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int i = 2;\n",
        "  initial begin : b\n",
        "    int j = 5, k = i + 1;\n",
        "    j = j + 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let [top] = found.design.roots()[..] else {
        panic!("one top-level instance");
    };
    let processes: Vec<&iapyx::design::Process> = found
        .design
        .processes_of(top)
        .map(|id| found.design.process(id))
        .collect();
    assert_eq!(processes.len(), 4);
    let block = found.design.object(object(&found, "top.b.j")).scope;
    let module = found.design.scope(block).parent.unwrap();
    for (index, scope, target, text) in [
        (0, module, "top.i", "i = 2;"),
        (1, block, "top.b.j", "j = 5;"),
        (2, block, "top.b.k", "k = i + 1;"),
    ] {
        assert_eq!(processes[index].scope, scope);
        let ProcessKind::Procedural {
            construct: Construct::VariableInit,
            body,
        } = &processes[index].kind
        else {
            panic!("a variable initialization: {:?}", processes[index].kind);
        };
        let StmtKind::Assign {
            blocking: true,
            lhs,
            ..
        } = &stmt(&found, *body).kind
        else {
            panic!("a blocking assignment");
        };
        assert_eq!(named(&found, *lhs), target);
        assert_eq!(found.design.stmt_text(*body), text);
    }
    let ProcessKind::Procedural { construct, body } = &processes[3].kind else {
        panic!("the initial block");
    };
    assert_eq!(*construct, Construct::Initial);
    assert_eq!(statements_of(&found, *body), ["j = j + 1;"]);
}

/// A `for` header that declares opens a scope for the loop (IEEE 1800
/// §12.7.1): the initializers are the first assignments of the loop, the
/// condition, the step and the body name the loop's variables, a name of
/// an enclosing scope is hidden inside the loop, and the loop's variables
/// are not names after the loop.
#[test]
fn a_for_header_that_declares_opens_a_scope_for_the_loop() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int j, s;\n",
        "  initial begin\n",
        "    j = 7;\n",
        "    for (int j = 0, k = 3; j < k; j++) s = s + j;\n",
        "    s = s + j;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let module_j = object(&found, "top.j");
    let module_s = object(&found, "top.s");
    let (_, body) = procedural(&found, "top", 0);
    assert_eq!(
        statements_of(&found, body),
        [
            "j = 7;",
            "for (begin j = 0; k = 3; end; j < k; j = j + 1) s = s + j;",
            "s = s + j;"
        ]
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let StmtKind::For {
        init,
        cond,
        step,
        body: loop_body,
    } = &stmt(&found, stmts[1]).kind
    else {
        panic!("a for statement");
    };
    let StmtKind::Block {
        name: None,
        stmts: initializers,
    } = &stmt(&found, init.unwrap()).kind
    else {
        panic!(
            "the initializers: {}",
            found.design.stmt_text(init.unwrap())
        );
    };
    let StmtKind::Assign {
        lhs: first,
        rhs: zero,
        ..
    } = &stmt(&found, initializers[0]).kind
    else {
        panic!("an assignment");
    };
    let StmtKind::Assign { lhs: second, .. } = &stmt(&found, initializers[1]).kind else {
        panic!("an assignment");
    };
    let Ref(loop_j) = expr(&found, *first).kind else {
        panic!("a name");
    };
    let Ref(loop_k) = expr(&found, *second).kind else {
        panic!("a name");
    };
    let loop_scope = found.design.object(loop_j).scope;
    assert_eq!(found.design.object(loop_k).scope, loop_scope);
    assert_eq!(declared(&found, loop_scope), ["j", "k"]);
    assert!(found.design.scope(loop_scope).name.is_empty());
    assert_eq!(
        found.design.scope(loop_scope).parent,
        Some(found.design.object(module_j).scope)
    );
    let loop_path = found.design.object_path(loop_j);
    assert!(
        loop_path.ends_with(".j") && loop_path.contains("unnamedblk"),
        "{loop_path}"
    );
    assert!(
        matches!(found.design.find(&loop_path), Some(Found::Object(again)) if again == loop_j),
        "{loop_path}"
    );
    let Const(Const::Int {
        value,
        signed: true,
    }) = &expr(&found, *zero).kind
    else {
        panic!("the integer zero");
    };
    assert_eq!(*value, Vec4::from_u64(32, 0));

    let mut condition = Vec::new();
    expression(&found, cond.unwrap(), &mut condition);
    assert_eq!(condition, [loop_j, loop_k]);
    let mut stepped = Vec::new();
    references(&found, step.unwrap(), &mut stepped);
    assert_eq!(stepped, [loop_j, loop_j]);
    let mut inside = Vec::new();
    references(&found, *loop_body, &mut inside);
    assert_eq!(inside, [module_s, module_s, loop_j]);
    let mut after = Vec::new();
    references(&found, stmts[2], &mut after);
    assert_eq!(after, [module_s, module_s, module_j]);
}

/// A `for` header lists two or more assignments in its initialization and
/// in its step (IEEE 1800 Annex A.6.8). Each is lowered in order, and two
/// or more of a clause are the statements of a block without a name, as
/// the initializers of a header that declares are. A step is an operator
/// assignment or an increment among the assignments, each as the blocking
/// assignment it stands for. A header with one assignment in a clause is
/// as it was.
#[test]
fn a_for_header_with_two_assignments_in_a_clause_lowers_each() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int i, j, k, c;\n",
        "  initial begin\n",
        "    for (i = 0, j = 10; i < j; i = i + 1, j = j - 1) c = c + 1;\n",
        "    for (int a = 0, b = 3; a < b; a++, b--) c = c + 1;\n",
        "    for (i = 0, j = 10, k = 5; i < j; i++, j -= 1, k = k + 2) c = c + 1;\n",
        "    for (i = 0; i < 3; i = i + 1) c = c + 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let (_, body) = procedural(&found, "top", 0);
    assert_eq!(
        statements_of(&found, body),
        [
            "for (begin i = 0; j = 10; end; i < j; begin i = i + 1; j = j - 1; end) c = c + 1;",
            "for (begin a = 0; b = 3; end; a < b; begin a = a + 1; b = b - 1; end) c = c + 1;",
            "for (begin i = 0; j = 10; k = 5; end; i < j; \
             begin i = i + 1; j = j - 1; k = k + 2; end) c = c + 1;",
            "for (i = 0; i < 3; i = i + 1) c = c + 1;",
        ]
    );
    // The block of a clause opens no scope: its assignments name the
    // objects of the instance, and the block stands where its first
    // statement does.
    assert_eq!(names(&found, "top"), ["i", "j", "k", "c"]);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let StmtKind::For { init, step, .. } = &stmt(&found, stmts[0]).kind else {
        panic!("a for statement");
    };
    let (init, step) = (init.unwrap(), step.unwrap());
    for (block, left, right) in [(init, "i", "j"), (step, "i", "j")] {
        let StmtKind::Block {
            name: None,
            stmts: parts,
        } = &stmt(&found, block).kind
        else {
            panic!("a block without a name: {}", found.design.stmt_text(block));
        };
        assert_eq!(parts.len(), 2);
        assert_eq!(stmt(&found, block).loc, stmt(&found, parts[0]).loc);
        for (part, name) in parts.iter().zip([left, right]) {
            let StmtKind::Assign { lhs, .. } = &stmt(&found, *part).kind else {
                panic!("an assignment: {}", found.design.stmt_text(*part));
            };
            assert_eq!(refers(&found, *lhs), name);
        }
    }
    // The assignments are those the header writes: the constants of the
    // initialization and the operations of the step.
    let StmtKind::Block { stmts: inits, .. } = &stmt(&found, init).kind else {
        unreachable!();
    };
    for (part, value) in inits.iter().zip([0u32, 10]) {
        let StmtKind::Assign { rhs, .. } = &stmt(&found, *part).kind else {
            unreachable!();
        };
        assert_eq!(integer(&found, *rhs), (32, format!("{value:032b}"), true));
    }
    let StmtKind::Block { stmts: steps, .. } = &stmt(&found, step).kind else {
        unreachable!();
    };
    for (part, op) in steps.iter().zip([BinaryOp::Add, BinaryOp::Sub]) {
        let StmtKind::Assign { rhs, .. } = &stmt(&found, *part).kind else {
            unreachable!();
        };
        let Binary {
            op: written, lhs, ..
        } = &expr(&found, *rhs).kind
        else {
            panic!("an operator: {}", found.design.expr_text(*rhs));
        };
        assert_eq!(*written, op);
        assert!(matches!(expr(&found, *lhs).kind, Ref(_)));
    }

    // The steps of a header that declares advance the variables of the loop.
    let StmtKind::For { step, .. } = &stmt(&found, stmts[1]).kind else {
        panic!("a for statement");
    };
    let mut stepped = Vec::new();
    references(&found, step.unwrap(), &mut stepped);
    // Each step reads and writes its own variable: `a`, `a`, `b`, `b`.
    assert_eq!(stepped.len(), 4);
    assert_eq!(stepped[0], stepped[1]);
    assert_eq!(stepped[2], stepped[3]);
    assert_ne!(stepped[0], stepped[2]);
    let loop_scope = found.design.object(stepped[0]).scope;
    assert!(found.design.scope(loop_scope).name.is_empty());

    // Three assignments of a clause keep their order: each initializer
    // names its variable, and each step reads and writes its own.
    let StmtKind::For { init, step, .. } = &stmt(&found, stmts[2]).kind else {
        panic!("a for statement");
    };
    let mut order = Vec::new();
    references(&found, init.unwrap(), &mut order);
    references(&found, step.unwrap(), &mut order);
    let written: Vec<String> = order
        .iter()
        .map(|object| found.design.object(*object).name.clone())
        .collect();
    assert_eq!(written, ["i", "j", "k", "i", "i", "j", "j", "k", "k"]);
}

/// Every variable assignment in the initialization of a `for` header uses
/// `=`, alone or in a comma-separated list (IEEE 1800 Annex A.6.8): an
/// increment, a decrement or an operator assignment there is an error at
/// its operator. The step takes them still.
#[test]
fn a_for_initialization_assigns_with_equals_only() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int i, j;\n",
        "  initial begin\n",
        "    for (i = 0, j++; i < 1; i++) ;\n",
        "    for (i = 0, j += 1; i < 1; i++) ;\n",
        "    for (i++, j = 0; i < 1; i++) ;\n",
        "    for (i += 1, j = 0; i < 1; i++) ;\n",
        "    for (--i, j--; i < 1; i++) ;\n",
        "    for (i = 0, j = 0; i < 1; i++, j += 1) ;\n",
        "    for (++i; i < 1; i = i + 1) ;\n",
        "    for (i++; i < 1; i = i + 1) ;\n",
        "    for (--i; i < 1; i = i + 1) ;\n",
        "    for (i--; i < 1; i = i + 1) ;\n",
        "    for (i += 1; i < 1; i = i + 1) ;\n",
        "    for (i = 0; i < 1; i = i + 1) ;\n",
        "  end\n",
        "endmodule\n",
    ));
    let errors: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    let expected = [
        ("top.sv:4:18", "++"),
        ("top.sv:5:19", "+="),
        ("top.sv:6:11", "++"),
        ("top.sv:7:12", "+="),
        ("top.sv:8:10", "--"),
        ("top.sv:8:16", "--"),
        ("top.sv:10:10", "++"),
        ("top.sv:11:11", "++"),
        ("top.sv:12:10", "--"),
        ("top.sv:13:11", "--"),
        ("top.sv:14:12", "+="),
    ];
    assert_eq!(errors.len(), expected.len(), "{}", found.render());
    for (error, (position, operator)) in errors.iter().zip(expected) {
        assert_eq!(error.code, Code::Syntax);
        let loc = error.loc.unwrap();
        assert_eq!(found.design.position(loc).unwrap().to_string(), position);
        assert_eq!(found.design.sources().text(loc), Some(operator));
        let message = format!("uses `=`, not `{operator}`");
        assert!(error.message.contains(&message), "{}", found.render());
    }
}

#[test]
fn a_constant_function_for_initialization_requires_equals() {
    let call = |initializer: &str, step: &str| {
        systemverilog(&format!(
            "module top;
  function automatic int f();
    int i = 4;
    for ({initializer}; i < 2; {step}) ;
    return i;
  endfunction
  localparam int P = f();
endmodule"
        ))
    };
    for (initializer, operator, column) in [
        ("++i", "++", 10),
        ("i++", "++", 11),
        ("--i", "--", 10),
        ("i--", "--", 11),
        ("i += 1", "+=", 12),
        ("i = 0, i++", "++", 18),
    ] {
        let found = call(initializer, "i = i + 1");
        let syntax: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|d| d.code == Code::Syntax && d.severity == Severity::Error)
            .collect();
        let [diagnostic] = syntax.as_slice() else {
            panic!(
                "expected a syntax error for `{initializer}`: {}",
                found.render()
            );
        };
        let loc = diagnostic.loc.unwrap();
        assert_eq!(
            found.design.position(loc).unwrap().to_string(),
            format!("top.sv:4:{column}")
        );
        assert_eq!(found.design.sources().text(loc), Some(operator));
        assert!(
            top_parameter(&found, "P").is_none(),
            "`{initializer}` produced a value"
        );
    }

    let control = call("i = 0", "i++");
    assert!(control.diagnostics.is_empty(), "{}", control.render());
    assert!(
        matches!(top_parameter(&control, "P"), Some(Const::Int { value, .. }) if value == Vec4::from_u64(32, 2))
    );
}

/// Read as Verilog-2005, an increment, a decrement or an operator
/// assignment in the initialization of a `for` header is a syntax error at
/// the first character of its operator, as it is in IEEE 1800 (Annex
/// A.6.8), and a header that assigns with `=` is read.
#[test]
fn a_for_initialization_with_an_increment_is_a_syntax_error_as_verilog_2005() {
    // Each initializer with the column of the first character of its
    // operator in the line below.
    let initializers = [
        ("++i", 16),
        ("i++", 17),
        ("--i", 16),
        ("i--", 17),
        ("i += 1", 18),
    ];
    for (initializer, column) in initializers {
        let found = plain(&format!(
            "module top;\n  integer i;\n  initial for ({initializer}; i < 1; i = i + 1) ;\nendmodule\n"
        ));
        let syntax: Vec<String> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic.severity == Severity::Error && diagnostic.code == Code::Syntax
            })
            .map(|diagnostic| {
                let loc = diagnostic.loc.unwrap();
                format!(
                    "{} `{}`: {}",
                    found.design.position(loc).unwrap(),
                    found.design.sources().text(loc).unwrap_or(""),
                    diagnostic.message
                )
            })
            .collect();
        let at_operator = format!("top.v:3:{column} ");
        assert!(
            syntax
                .iter()
                .any(|reported| reported.starts_with(&at_operator)),
            "`{initializer}` as Verilog-2005 reports no syntax error at {at_operator}: {syntax:#?}"
        );
    }
    let found =
        plain("module top;\n  integer i;\n  initial for (i = 0; i < 1; i = i + 1) ;\nendmodule\n");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
}

#[test]
fn a_for_step_call_uses_function_call_lowering() {
    let found = systemverilog(
        r#"function automatic int other(); return 0; endfunction
        module top;
        function automatic int step(input int x = 0); return x + 1; endfunction
        initial for (int i = 0; i < 2; step(i), i++, step) ;
        initial for (;; $unit::other()) ;
    endmodule"#,
    );
    let calls: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("a call of a function `step`"))
        .map(|d| found.design.sources().text(d.loc.unwrap()).unwrap())
        .collect();
    assert_eq!(calls, ["step(i)", "step"], "{}", found.render());
    assert!(found
        .diagnostics
        .iter()
        .any(|d| d.message.contains("a call of a function `$unit.other`")));
    assert!(!found.design.is_complete());
    let StmtKind::For {
        step: Some(step), ..
    } = stmt(&found, procedural(&found, "top", 0).1).kind
    else {
        panic!("missing for step")
    };
    let StmtKind::Block { stmts, .. } = &stmt(&found, step).kind else {
        panic!("missing step list")
    };
    assert_eq!(stmts.len(), 3);
    for (index, arity) in [(0, 1), (2, 0)] {
        let StmtKind::Call { call } = stmt(&found, stmts[index]).kind else {
            panic!("missing call")
        };
        let Call {
            callee: iapyx::design::Callee::Function(name),
            args,
        } = &expr(&found, call).kind
        else {
            panic!("missing function")
        };
        assert_eq!(name, "step");
        assert_eq!(args.len(), arity);
        if let Some(arg) = args.first() {
            assert_eq!(refers(&found, *arg), "i");
        }
    }
}

#[test]
fn a_constant_function_runs_its_for_step_calls_after_the_body() {
    let found = systemverilog(
        r#"module top;
        function automatic int square(input int n); return n * n; endfunction
        function automatic int compute();
            string s = "abc";
            for (int i = 0; ; square(i), s.putc(i, "X"), i++) begin
                if (i == 2) break;
            end
            return s == "XXc";
        endfunction
        localparam OK = compute();
    endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(
        matches!(top_parameter(&found, "OK"), Some(Const::Int { value, .. }) if value == Vec4::from_u64(32, 1))
    );
}

#[test]
fn a_for_step_list_with_a_trailing_comma_is_an_error() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int i, j;\n",
        "  initial for (i = 0; i < 1; i++, j++,) ;\n",
        "endmodule\n",
    ));
    assert!(
        !problems(&found, Severity::Error).is_empty(),
        "{}",
        found.render()
    );
}

/// IEEE 1364-2005 gives each clause of a `for` header one assignment
/// (Annex A.6.8). Read as Verilog-2005, a second assignment in the
/// initialization or in the step is an error at the comma before it, as
/// Icarus Verilog 13.0 refuses the header under `-g2005`. The assignments
/// are lowered as they are read as IEEE 1800, and a header with one
/// assignment in each clause is as it was.
#[test]
fn a_second_assignment_in_a_for_header_requires_systemverilog() {
    let found = plain(concat!(
        "module top;\n",
        "  integer i, j, c;\n",
        "  initial begin\n",
        "    for (i = 0, j = 10; i < j; i = i + 1) c = c + 1;\n",
        "    for (i = 0; i < j; i = i + 1, j = j - 1) c = c + 1;\n",
        "    for (i = 0, j = 10; i < j; i = i + 1, j = j - 1) c = c + 1;\n",
        "    for (i = 0; i < 3; i = i + 1) c = c + 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:4:15: a second assignment in the initialization of a `for` header requires SystemVerilog",
            "top.v:5:33: a second assignment in the step of a `for` header requires SystemVerilog",
            "top.v:6:15: a second assignment in the initialization of a `for` header requires SystemVerilog",
            "top.v:6:41: a second assignment in the step of a `for` header requires SystemVerilog",
        ],
        "{}",
        found.render()
    );
    for diagnostic in found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
    {
        assert_eq!(diagnostic.code, Code::Syntax);
        assert_eq!(
            found.design.sources().text(diagnostic.loc.unwrap()),
            Some(",")
        );
    }
    assert!(found
        .design
        .stmt_text(procedural(&found, "top", 0).1)
        .contains(
            "for (begin i = 0; j = 10; end; i < j; begin i = i + 1; j = j - 1; end) c = c + 1;"
        ));

    // Read as IEEE 1800, the same header is read.
    let read = systemverilog(concat!(
        "module top;\n",
        "  int i, j, c;\n",
        "  initial for (i = 0, j = 10; i < j; i = i + 1, j = j - 1) c = c + 1;\n",
        "endmodule\n",
    ));
    assert!(read.diagnostics.is_empty(), "{}", read.render());
    assert!(read.design.is_complete());
}

/// A variable a `for` header declares, or a block without a name
/// declares, is not a name after the loop or the block, as both references
/// refuse each; a name a block declares twice is an error, as each refuses.
#[test]
fn a_block_variable_is_not_a_name_outside_its_block_and_is_declared_once() {
    for (text, problem) in [
        (
            concat!(
                "module top;\n  initial begin\n    for (int j = 0; j < 2; j++) ;\n",
                "    j = 1;\n  end\nendmodule\n"
            ),
            "top.sv:4:5: nothing declares `j`",
        ),
        (
            concat!(
                "module top;\n  initial begin\n    int i;\n    i = 1;\n  end\n",
                "  initial i = 2;\nendmodule\n"
            ),
            "top.sv:6:11: nothing declares `i`",
        ),
        (
            "module top;\n  initial begin : b\n    integer i;\n    int i;\n  end\nendmodule\n",
            "top.sv:4:9: `i` is declared twice in one scope",
        ),
        (
            "module top;\n  initial begin : outer_b\n    int item;\n    begin : item int v; end\n  end\nendmodule\n",
            "top.sv:4:13: `item` is declared twice in one scope",
        ),
    ] {
        let found = systemverilog(text);
        assert_eq!(
            problems(&found, Severity::Error),
            [problem.to_owned()],
            "{text}"
        );
    }
}

#[test]
fn procedural_references_bind_both_spellings_of_an_identifier_to_the_same_object() {
    let found = systemverilog(
        r"module top;
        int x, k;
        event e;
        initial begin : b
            int \x ;
            event \e ;
            x = 7;
            -> e;
            @(e) ;
            for (int \k = 0; k < 2; k++) x = \k ;
        end
    endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let x = object(&found, r"top.b.\x");
    let e = object(&found, r"top.b.\e");
    let k = object(&found, r"top.b.unnamedblk1.\k");
    assert_eq!(found.design.object(x).name, r"\x");
    assert_eq!(object(&found, "top.b.x"), x);
    assert_eq!(object(&found, "top.b.e"), e);
    assert_eq!(object(&found, "top.b.unnamedblk1.k"), k);
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("expected block");
    };
    for (statement, expected) in stmts.iter().zip([x, e, e]) {
        let mut ids = Vec::new();
        references(&found, *statement, &mut ids);
        assert_eq!(ids, [expected]);
    }
    let StmtKind::For {
        init: Some(init),
        cond: Some(cond),
        step: Some(step),
        body,
    } = stmt(&found, stmts[3]).kind
    else {
        panic!("expected for loop");
    };
    assert_eq!(reads(&found, cond), [k]);
    for (statement, expected) in [(init, &[k][..]), (step, &[k, k]), (body, &[x, k])] {
        let mut ids = Vec::new();
        references(&found, statement, &mut ids);
        assert_eq!(ids, expected);
    }
}

#[test]
fn procedural_duplicate_names_are_compared_by_identifier_key() {
    for (first, second) in [("x", r"\x"), (r"\x", "x")] {
        let found = systemverilog(&format!(
            "module top; initial begin : b int {first} ; int {second} ; end endmodule"
        ));
        let [duplicate] = found.diagnostics.as_slice() else {
            panic!("{}", found.render());
        };
        assert_eq!(duplicate.code, Code::Duplicate);
        assert!(duplicate.notes[0].loc.start < duplicate.loc.unwrap().start);
        let Some(Found::Scope(block)) = found.design.find("top.b") else {
            panic!("expected b");
        };
        assert_eq!(declared(&found, block), [first]);
    }
}

#[test]
fn procedural_initializers_resolve_names_at_their_declaration_position() {
    for (declaration, in_loop) in [
        ("begin : b int y = x, x = 7, z = x; end", false),
        ("for (int y = x, x = 7, z = x; y < 8; y++) ;", true),
    ] {
        let found = systemverilog(&format!(
            "module top; int x = 5; initial {declaration} endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let (scope, initializers) = if in_loop {
            let (_, body) = procedural(&found, "top", 1);
            let StmtKind::For {
                init: Some(init), ..
            } = stmt(&found, body).kind
            else {
                panic!("expected for loop");
            };
            ("top.unnamedblk1", stmt(&found, init).children())
        } else {
            let initializers = (1..=3)
                .map(|n| {
                    let (kind, body) = procedural(&found, "top", n);
                    assert_eq!(kind, Construct::VariableInit);
                    body
                })
                .collect();
            ("top.b", initializers)
        };
        let local = |name: &str| object(&found, &format!("{scope}.{name}"));
        let mut ids = Vec::new();
        for statement in initializers {
            references(&found, statement, &mut ids);
        }
        assert_eq!(
            ids,
            [
                local("y"),
                object(&found, "top.x"),
                local("x"),
                local("z"),
                local("x")
            ]
        );

        for outer_after_use in ["", "int x;"] {
            let source = format!("module top; initial {declaration} {outer_after_use} endmodule");
            let found = systemverilog(&source);
            let [error] = found.diagnostics.as_slice() else {
                panic!("{}", found.render());
            };
            assert_eq!(error.code, Code::Undeclared);
            assert_eq!(error.message, "`x` is used before its declaration");
            assert_eq!(
                error.loc.unwrap().start as usize,
                source.find("y = x").unwrap() + 4
            );
            assert_eq!(
                error.notes[0].loc.start as usize,
                source.find("x = 7").unwrap()
            );
        }
    }
}

#[test]
fn a_named_block_hides_an_enclosing_variable_at_the_assignment() {
    for (nested, label) in [
        ("begin : LABEL int v; end x = 7;", "x"),
        ("x = 7; if (1) fork : LABEL int v; join", r"\x"),
    ] {
        let source = format!(
            "module top; initial begin : outer_b int x; begin : inner_b {nested} end end endmodule"
        );
        let program = source.replace("LABEL", label);
        let found = systemverilog(&program);
        let [error] = found.diagnostics.as_slice() else {
            panic!("expected a single error for {nested}: {}", found.render());
        };
        assert_eq!(error.severity, Severity::Error);
        assert_eq!(
            error.message,
            "`x` names a block and cannot be used as a value"
        );
        assert_eq!(
            error.loc.unwrap().start as usize,
            program.find("x = 7").unwrap()
        );
        let mut ids = Vec::new();
        references(&found, procedural(&found, "top", 0).1, &mut ids);
        assert!(ids.is_empty());

        let renamed = source.replace("LABEL", "other");
        let found = systemverilog(&renamed);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        references(&found, procedural(&found, "top", 0).1, &mut ids);
        assert_eq!(ids, [object(&found, "top.outer_b.x")]);
    }
}

fn block_probe(text: &str) -> Result<Vec<String>, String> {
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(text),
    )];
    iapyx::elab::probe::lines(files, Some("top"))
}

#[test]
fn hierarchical_declarations_hide_outer_parameters_in_procedural_scopes() {
    for (declaration, kind) in [
        ("if (1) begin : NAME int z; end", "a generate block"),
        ("if (0) begin : NAME int z; end", "a generate block"),
        ("leaf NAME ();", "an instance"),
        (r"leaf \NAME [1:0] ();", "an instance"),
        ("genvar NAME;", "a genvar outside its generate loop"),
    ] {
        let source = format!(
            r#"module leaf; endmodule
            module top;
                parameter x = 8;
                if (1) begin : g
                    initial begin : b
                        int n = x;
                        logic [x-1:0] y;
                        for (int i = x; i < 1; i++) ;
                        $display("%m %0d", $bits(y));
                    end
                    {declaration}
                end
            endmodule"#
        );
        let bad = source.replace("NAME", "x");
        let found = systemverilog(&bad);
        assert_eq!(
            found.diagnostics.len(),
            3,
            "{declaration}: {}",
            found.render()
        );
        for prefix in ["int n = ", "logic [", "int i = "] {
            let start = bad.find(prefix).unwrap() + prefix.len();
            assert!(
                found
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == Severity::Error
                        && d.loc.is_some_and(
                            |loc| loc.start as usize == start && loc.end as usize == start + 1
                        )
                        && d.message == format!("`x` names {kind} and cannot be used as a value")),
                "{declaration}: {}",
                found.render()
            );
        }
        assert!(block_probe(&bad).is_err(), "{declaration}");
        let outer = object(&found, "top.x");
        assert!(!found
            .design
            .exprs()
            .iter()
            .any(|expr| matches!(expr.kind, ExprKind::Ref(id) if id == outer)));

        let renamed = source.replace("NAME", "other");
        let found = systemverilog(&renamed);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let outer = object(&found, "top.x");
        assert_eq!(
            found
                .design
                .exprs()
                .iter()
                .filter(|expr| matches!(expr.kind, ExprKind::Ref(id) if id == outer))
                .count(),
            2
        );
        let ty = found.design.object(object(&found, "top.g.b.y")).ty;
        assert_eq!(found.design.r#type(ty).width(), Some(8));
        assert_eq!(block_probe(&renamed).unwrap(), ["top.g.b 8"]);
    }
}

#[test]
fn a_probe_respects_the_assigned_name_of_an_unnamed_generate_block() {
    let source = r#"module top;
        parameter genblk1 = 8;
        if (1) begin : g
            if (1) begin int z; end
            initial begin : b
                logic [genblk1-1:0] y;
                $display("%m %0d", $bits(y));
            end
        end
    endmodule"#;
    let found = systemverilog(source);
    assert!(
        found.render().contains("`genblk1` names a generate block"),
        "{}",
        found.render()
    );
    assert!(block_probe(source).is_err());
    let renamed = source.replace("begin int z", "begin : other int z");
    assert_eq!(block_probe(&renamed).unwrap(), ["top.g.b 8"]);
}

#[test]
fn a_block_label_hides_outer_names_in_ranges_and_display_probes() {
    let program = r#"module top;
        function int same(input int n); return n; endfunction
        initial begin : outer_b
            int x;
            begin : inner_b
                logic [$bits(x)-1:0] y;
                logic [same($bits(x))-1:0] z;
                $display("%m %0d", $bits(x));
                begin : x end
            end
        end
    endmodule"#;
    let found = systemverilog(program);
    for line in [6, 7] {
        assert!(
            found
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error
                    && found.design.position(d.loc.unwrap()).unwrap().line == line),
            "{}",
            found.render()
        );
    }
    assert!(block_probe(program)
        .unwrap_err()
        .contains("`x` names a block"));
    let renamed = program.replace("begin : x end", "begin : other end");
    let found = systemverilog(&renamed);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for path in ["top.outer_b.inner_b.y", "top.outer_b.inner_b.z"] {
        let ty = found.design.object(object(&found, path)).ty;
        assert_eq!(found.design.r#type(ty).width(), Some(32));
    }
    assert_eq!(block_probe(&renamed).unwrap(), ["top.outer_b.inner_b 32"]);
}

#[test]
fn duplicate_named_blocks_are_reported_in_their_declaring_scope() {
    for outer in ["begin", "begin : outer_b"] {
        let found = systemverilog(&format!(
            "module top;\n  initial {outer}\n    int counter;\n    begin : step counter = 1; end\n    begin : step counter = 2; end\n  end\nendmodule"
        ));
        let [duplicate] = found.diagnostics.as_slice() else {
            panic!("{}", found.render())
        };
        assert_eq!(duplicate.code, Code::Duplicate);
        assert!(duplicate.message.contains("`step`"));
        assert_eq!(
            found.design.position(duplicate.loc.unwrap()).unwrap().line,
            5
        );
        assert_eq!(
            found.design.position(duplicate.notes[0].loc).unwrap().line,
            4
        );
    }
}

/// A declaration assignment inside a block, and a declaration in a block
/// without a name, are of IEEE 1800 (IEEE 1364-2005 §9.8.1).
/// Read as Verilog-2005 each is an error where it stands, as Icarus
/// Verilog reports it; the rest of the block is read, and the initializer
/// makes no process.
#[test]
fn a_block_declaration_assignment_and_an_unnamed_block_declaration_require_systemverilog() {
    let assigned =
        plain("module top;\n  initial begin : b integer i = 1; i = i + 1; end\nendmodule\n");
    assert_eq!(
        problems(&assigned, Severity::Error),
        ["top.v:2:31: a variable declaration assignment inside a block requires SystemVerilog"],
        "{}",
        assigned.render()
    );
    assert_eq!(
        assigned.design.stmt_text(procedural(&assigned, "top", 0).1),
        "begin : b i = i + 1; end",
        "{}",
        assigned.render()
    );
    assert_eq!(
        assigned
            .design
            .processes_of(instance(&assigned, "top"))
            .count(),
        1
    );

    let unnamed = plain("module top;\n  initial begin integer i; i = 1; end\nendmodule\n");
    assert_eq!(
        problems(&unnamed, Severity::Error),
        ["top.v:2:17: a declaration in a block without a name requires SystemVerilog"],
        "{}",
        unnamed.render()
    );
    assert_eq!(
        unnamed.design.stmt_text(procedural(&unnamed, "top", 0).1),
        "begin i = 1; end",
        "{}",
        unnamed.render()
    );
    assert_eq!(names(&unnamed, "top"), Vec::<String>::new());
}

/// A `parameter` or a `localparam` declared in a block is declared in the
/// scope of the block, with its value read as a constant expression in
/// that scope (IEEE 1364-2005 §9.8.1, §12.2.2; IEEE 1800 §9.8.1, §6.20.1):
/// a parameter of the instance gives a name, a parameter declared before
/// gives one to a parameter after it, a range of the block and a statement
/// of the block read it, and the enclosing scope does not see it. A block
/// label and a parameter of the block may share a name.
#[test]
fn a_parameter_declared_in_a_block_is_read_in_the_scope_of_the_block() {
    use iapyx::design::ParameterOrigin;
    let program = concat!(
        "module top;\n",
        "  parameter W = 4;\n",
        "  initial begin : blk\n",
        "    localparam N = W + 1, M = N * 2;\n",
        "    parameter q = 2;\n",
        "    reg [N-1:0] r;\n",
        "    r = q;\n",
        "    $display(\"%m N=%0d M=%0d q=%0d\", N, M, q);\n",
        "  end\n",
        "  initial begin : x\n",
        "    localparam x = 1;\n",
        "    $display(\"%m x=%0d\", x);\n",
        "  end\n",
        "endmodule\n",
    );
    let found = plain(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    assert_eq!(names(&found, "top"), ["W"]);
    let Some(Found::Scope(block)) = found.design.find("top.blk") else {
        panic!("no scope `top.blk`: {}", found.render());
    };
    assert_eq!(declared(&found, block), ["N", "M", "q", "r"]);
    for (name, value, ty, local, line, column) in [
        (
            "N",
            Some(Const::int(5, 32, true)),
            "signed logic [31:0]",
            true,
            4,
            16,
        ),
        (
            "M",
            Some(Const::int(10, 32, true)),
            "signed logic [31:0]",
            true,
            4,
            27,
        ),
        (
            "q",
            Some(Const::int(2, 32, true)),
            "signed logic [31:0]",
            false,
            5,
            15,
        ),
    ] {
        let object = found
            .design
            .object(object(&found, &format!("top.blk.{name}")));
        assert_eq!(found.design.r#type(object.ty).to_string(), ty, "{name}");
        let ObjKind::Param {
            local: declared_local,
            value: found_value,
            origin,
            default,
            ..
        } = &object.kind
        else {
            panic!("`{name}` is {:?}, not a parameter", object.kind);
        };
        assert_eq!(
            (*declared_local, found_value, *origin),
            (local, &value, ParameterOrigin::Default),
            "{name}"
        );
        assert!(default.is_some(), "{name}");
        assert_eq!(
            found
                .design
                .position(object.loc)
                .map(|at| (at.line, at.column)),
            Some((line, column)),
            "{name}"
        );
    }
    assert_eq!(
        found.design.object_path(object(&found, "top.blk.N")),
        "top.blk.N"
    );
    let r = found.design.object(object(&found, "top.blk.r"));
    assert_eq!(found.design.r#type(r.ty).to_string(), "logic [4:0]");
    let (_, body) = procedural(&found, "top", 0);
    let StmtKind::Block { name, stmts } = &stmt(&found, body).kind else {
        panic!("a sequential block: {}", found.render());
    };
    assert_eq!(name.as_deref(), Some("blk"));
    assert_eq!(stmts.len(), 2);
    let StmtKind::Assign { lhs, rhs, .. } = &stmt(&found, stmts[0]).kind else {
        panic!("the block opens with the assignment: {}", found.render());
    };
    assert_eq!(
        (named(&found, *lhs), named(&found, *rhs)),
        ("top.blk.r".to_owned(), "top.blk.q".to_owned())
    );
    assert_eq!(
        probes(program, Language::Verilog2005),
        ["top.blk N=5 M=10 q=2", "top.x x=1"]
    );
}

/// A parameter of a block takes the type its declaration writes, and its
/// value is converted to that type, as a parameter of a module is (IEEE
/// 1364-2005 §12.2.2; IEEE 1800 §6.20.2, §6.11.2). A parameter of a
/// parallel block is declared in the scope of the block as well.
#[test]
fn a_parameter_of_a_block_takes_the_type_its_declaration_writes() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam W = 3;\n",
        "  initial begin : blk\n",
        "    localparam [W*2-1:0] N = 1;\n",
        "    localparam signed [W-1:0] S = -1;\n",
        "    localparam [3:0] T = 20;\n",
        "    localparam integer I = 7 / 2;\n",
        "    localparam real R = W / 2.0;\n",
        "    localparam string X = {\"a\", \"b\"};\n",
        "    localparam bit [3:0] B = 4'bx1;\n",
        "    localparam U = 3;\n",
        "    localparam signed [7:0] V = -8 + N;\n",
        "  end\n",
        "  initial fork : par\n",
        "    localparam K = 7;\n",
        "  join\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let parameter = |path: &str| {
        let object = found.design.object(object(&found, path));
        (
            found.design.r#type(object.ty).to_string(),
            object.kind.clone(),
        )
    };
    for (name, ty, value) in [
        ("N", "logic [5:0]", Some(Const::int(1, 6, false))),
        ("S", "signed logic [2:0]", Some(Const::int(7, 3, true))),
        ("T", "logic [3:0]", Some(Const::int(4, 4, false))),
        ("I", "integer", Some(Const::int(3, 32, true))),
        ("R", "real", Some(Const::Real(1.5))),
        ("X", "string", Some(Const::Str(b"ab".to_vec()))),
        ("B", "bit [3:0]", Some(Const::int(1, 4, false))),
        ("U", "signed logic [31:0]", Some(Const::int(3, 32, true))),
        ("V", "signed logic [7:0]", Some(Const::int(249, 8, true))),
    ] {
        let path = format!("top.blk.{name}");
        let (found_ty, kind) = parameter(&path);
        assert_eq!(found_ty, ty, "{path}");
        let ObjKind::Param {
            value: found_value, ..
        } = kind
        else {
            panic!("`{path}` is {kind:?}");
        };
        assert_eq!(found_value, value, "{path}");
    }
    let (ty, kind) = parameter("top.par.K");
    assert_eq!(ty, "signed logic [31:0]");
    let ObjKind::Param { local, value, .. } = kind else {
        panic!("`top.par.K` is not a parameter");
    };
    assert_eq!((local, value), (true, Some(Const::int(7, 32, true))));
}

#[test]
fn block_value_parameter_rejects_a_data_type_initializer() {
    let found = systemverilog(concat!(
        "module top; initial begin : blk\n",
        "  localparam int A = real;\n",
        "  localparam B = int;\n",
        "  localparam logic [7:0] C = int;\n",
        "  localparam type T = real;\n",
        "  localparam T R = 2.5;\n",
        "end endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:2:22: the value parameter `A` of `top` takes an expression, not the type `real`",
            "top.sv:3:18: the value parameter `B` of `top` takes an expression, not the type `int`",
            "top.sv:4:30: the value parameter `C` of `top` takes an expression, not the type `int`",
        ],
        "{}",
        found.render()
    );
    assert_eq!(value_of(&found, "top.blk.R"), Some(Const::Real(2.5)));
}

/// The display probes of text read as one language, sorted.
fn probes(program: &str, language: Language) -> Vec<String> {
    let files = vec![SourceFile::new("top.sv", language.parse(program))];
    let mut lines = iapyx::elab::probe::lines(files, Some("top")).expect("the probes print");
    lines.sort();
    lines
}

/// A parameter of a block is read for each instance, with the parameters
/// that instance took, and for each iteration of a generate loop that
/// holds it, with the loop index (IEEE 1364-2005 §12.2.1, §12.4.1; IEEE
/// 1800 §23.10, §27.4).
#[test]
fn a_parameter_of_a_block_is_read_for_each_instance_and_each_iteration() {
    let program = concat!(
        "module sub;\n",
        "  parameter W = 1;\n",
        "  initial begin : blk\n",
        "    localparam N = W * 2;\n",
        "    $display(\"%m N=%0d\", N);\n",
        "  end\n",
        "endmodule\n",
        "module top;\n",
        "  parameter P = 2;\n",
        "  genvar i;\n",
        "  generate\n",
        "    for (i = 0; i < 2; i = i + 1) begin : g\n",
        "      initial begin : blk\n",
        "        localparam N = P + i;\n",
        "        $display(\"%m N=%0d\", N);\n",
        "      end\n",
        "    end\n",
        "  endgenerate\n",
        "  sub a();\n",
        "  defparam b.W = 5;\n",
        "  sub b();\n",
        "endmodule\n",
    );
    let found = plain(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    for (path, value) in [
        ("top.a.blk.N", 2),
        ("top.b.blk.N", 10),
        ("top.g[0].blk.N", 2),
        ("top.g[1].blk.N", 3),
    ] {
        let object = found.design.object(object(&found, path));
        let ObjKind::Param {
            local: true,
            value: Some(Const::Int { value: bits, .. }),
            ..
        } = &object.kind
        else {
            panic!("{path}: {:?}", object.kind);
        };
        assert_eq!(bits.to_u64(), Some(value), "{path}");
    }
    assert_eq!(
        probes(program, Language::Verilog2005),
        [
            "top.a.blk N=2",
            "top.b.blk N=10",
            "top.g[0].blk N=2",
            "top.g[1].blk N=3",
        ]
    );
}

/// A parameter of a block hides a parameter of an enclosing scope with the
/// same name, a block inside it reads it in its value and in its ranges,
/// and it is no name in a block beside it or in the module (IEEE 1364-2005
/// §9.8.1; IEEE 1800 §6.20, §23.9).
#[test]
fn a_parameter_of_a_block_hides_an_enclosing_name_and_is_no_name_after_the_block() {
    let found = plain(concat!(
        "module top;\n",
        "  parameter N = 100;\n",
        "  initial begin : blk\n",
        "    localparam N = 5;\n",
        "    reg [N-1:0] r;\n",
        "    begin : inner\n",
        "      localparam M = N * 2;\n",
        "      reg [M-1:0] s;\n",
        "    end\n",
        "    r = 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let value = |path: &str| match &found.design.object(object(&found, path)).kind {
        ObjKind::Param { value, .. } => value.clone(),
        kind => panic!("`{path}` is {kind:?}"),
    };
    let ty = |path: &str| {
        found
            .design
            .r#type(found.design.object(object(&found, path)).ty)
            .to_string()
    };
    assert_eq!(value("top.blk.N"), Some(Const::int(5, 32, true)));
    assert_eq!(ty("top.blk.r"), "logic [4:0]");
    assert_eq!(value("top.blk.inner.M"), Some(Const::int(10, 32, true)));
    assert_eq!(ty("top.blk.inner.s"), "logic [9:0]");
    assert_eq!(value("top.N"), Some(Const::int(100, 32, true)));

    let outside = plain(concat!(
        "module top;\n",
        "  parameter W = 4;\n",
        "  initial begin : blk\n",
        "    localparam N = W + 1;\n",
        "  end\n",
        "  initial $display(\"top N=%0d\", N);\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&outside, Severity::Error),
        ["top.v:6:33: nothing declares `N`"]
    );
    let beside = plain(concat!(
        "module top;\n",
        "  parameter W = 4;\n",
        "  initial begin : b1\n",
        "    localparam N = W + 1;\n",
        "  end\n",
        "  initial begin : b2\n",
        "    localparam M = N;\n",
        "    $display(\"%m M=%0d\", M);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&beside, Severity::Error),
        ["top.v:7:20: `N` is not a name this scope knows"]
    );
    assert_eq!(beside.diagnostics[0].code, Code::Parameter);
    assert_eq!(beside.diagnostics.len(), 1);
    assert_eq!(
        value_of(&beside, "top.b2.M"),
        None,
        "a value that could not be read"
    );
}

/// The value of a parameter object; `None` when elaboration could not
/// read it.
fn value_of(found: &Elaborated, path: &str) -> Option<Const> {
    match &found.design.object(object(found, path)).kind {
        ObjKind::Param { value, .. } => value.clone(),
        kind => panic!("`{path}` is {kind:?}"),
    }
}

/// A parameter of a block reads no variable of its block: its value is a
/// constant expression (IEEE 1364-2005 §12.2.2), which both references
/// refuse a variable of. Nor does a specparam give it a value (IEEE 1800
/// §6.20.5), as Verilator 5.054 refuses it. Each is reported at the name
/// read, and the parameter takes no value.
#[test]
fn a_parameter_of_a_block_reads_no_variable_and_no_specparam() {
    let found = plain(concat!(
        "module top;\n",
        "  specparam T = 2;\n",
        "  initial begin : blk\n",
        "    integer v;\n",
        "    localparam N = v + 1;\n",
        "    localparam M = T + 1;\n",
        "    v = 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:5:20: `v` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums",
            "top.v:6:20: `T` is a specparam: its value is unavailable in this constant expression",
        ],
        "{}",
        found.render()
    );
    assert!(found
        .diagnostics
        .iter()
        .all(|diagnostic| diagnostic.code == Code::Parameter));
    assert_eq!(
        (value_of(&found, "top.blk.N"), value_of(&found, "top.blk.M")),
        (None, None)
    );
}

/// A parameter of a block calls a constant function with the names of the
/// block in scope, names a type parameter of the module and takes an
/// unpacked array, as a parameter of a module does (IEEE 1364-2005
/// §10.3.5; IEEE 1800 §6.20.2, §6.20.3, §10.9).
#[test]
fn a_parameter_of_a_block_calls_a_constant_function_and_names_a_type() {
    use iapyx::design::Dim;
    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter type T = int;\n",
        "  localparam W = 3;\n",
        "  function automatic integer twice(input integer x); twice = x * 2; endfunction\n",
        "  initial begin : blk\n",
        "    localparam N = twice(W) + 1;\n",
        "    localparam type U = T;\n",
        "    localparam U V = 3;\n",
        "    localparam A [0:1] = '{1, 0};\n",
        "    $display(\"%m N=%0d V=%0d\", N, V);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    assert_eq!(value_of(&found, "top.blk.N"), Some(Const::int(7, 32, true)));
    let u = found.design.object(object(&found, "top.blk.U"));
    let int = found
        .design
        .r#type(found.design.object(object(&found, "top.T")).ty)
        .clone();
    assert_eq!(found.design.r#type(u.ty), &int);
    assert_eq!(value_of(&found, "top.blk.U"), Some(Const::Type(u.ty)));
    assert_eq!(found.design.r#type(u.ty).to_string(), "int");
    let v = found.design.object(object(&found, "top.blk.V"));
    assert_eq!(found.design.r#type(v.ty), &int);
    assert_eq!(value_of(&found, "top.blk.V"), Some(Const::int(3, 32, true)));
    let a = found.design.object(object(&found, "top.blk.A"));
    assert_eq!(found.design.r#type(a.ty).unpacked, [Dim::new(0, 1)]);
    assert_eq!(
        value_of(&found, "top.blk.A"),
        Some(Const::Array(vec![
            Const::int(1, 1, false),
            Const::int(0, 1, false)
        ]))
    );
}

/// A parameter in a block without a name is of IEEE 1800 with every other
/// declaration there: IEEE 1364-2005 gives a block that declares a name
/// (A.6.3). Read as Verilog-2005 it is an error where it stands.
#[test]
fn a_parameter_in_a_block_without_a_name_requires_systemverilog() {
    let program = concat!(
        "module top;\n",
        "  initial begin\n",
        "    localparam N = 1;\n",
        "    $display(\"%m N=%0d\", N);\n",
        "  end\n",
        "endmodule\n",
    );
    let verilog = plain(program);
    assert_eq!(
        problems(&verilog, Severity::Error),
        ["top.v:3:5: a declaration in a block without a name requires SystemVerilog"],
        "{}",
        verilog.render()
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    assert!(matches!(
        found.design.find("top.unnamedblk1.N"),
        Some(Found::Object(_))
    ));
    // A block without a name is no segment of a path (IEEE 1800 §9.3.5).
    assert_eq!(probes(program, Language::SystemVerilog), ["top N=1"]);
}

/// Two parameters of one name in a block, and a parameter named as a
/// variable of its block, are reported at the later declaration (IEEE
/// 1364-2005 §4.5.1), and no value is read for it.
#[test]
fn a_parameter_of_a_block_declared_twice_is_reported() {
    let found = plain(concat!(
        "module top;\n",
        "  initial begin : blk\n",
        "    localparam N = 1;\n",
        "    localparam N = 2;\n",
        "    integer k;\n",
        "    parameter k = 3;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:4:16: `N` is declared twice in one scope",
            "top.v:6:15: `k` is declared twice in one scope",
        ],
        "{}",
        found.render()
    );
    assert_eq!(value_of(&found, "top.blk.N"), Some(Const::int(1, 32, true)));
    assert_eq!(names(&found, "top"), Vec::<String>::new());
}

/// A constant function called by a parameter of a block reads its argument
/// in the block: a parameter the block declares hides a parameter of the
/// module with the name (IEEE 1364-2005 §9.8.1), as both pinned references
/// read it, `N=6`.
#[test]
fn a_constant_function_argument_reads_the_parameter_of_the_block() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam W = 1;\n",
        "  function automatic integer twice(input integer x); twice = x * 2; endfunction\n",
        "  initial begin : blk\n",
        "    localparam W = 3;\n",
        "    localparam N = twice(W);\n",
        "    $display(\"%m N=%0d\", N);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(value_of(&found, "top.blk.N"), Some(Const::int(6, 32, true)));
}

/// `$bits` of a select of a parameter of a block is the width of the select
/// (IEEE 1800 §20.6.2), in a parameter of the block and in a probe: both
/// pinned references print 4.
#[test]
fn a_bits_of_a_select_of_a_parameter_of_a_block_is_the_width_of_the_select() {
    let program = concat!(
        "module top;\n",
        "  initial begin : blk\n",
        "    localparam [7:0] P = 8'h3c;\n",
        "    localparam B = $bits(P[3:0]);\n",
        "    $display(\"%m B=%0d Q=%0d\", B, $bits(P[3:0]));\n",
        "  end\n",
        "endmodule\n",
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(value_of(&found, "top.blk.B"), Some(Const::int(4, 32, true)));
    assert_eq!(
        probes(program, Language::SystemVerilog),
        ["top.blk B=4 Q=4"]
    );
}

/// A data type a range reads and this stage does not is reported as a
/// constant expression it cannot read, and the report ends there. The query
/// stands in a subtraction, which the typing evaluator reads whole, so the
/// query is its reading and takes its words (IEEE 1800-2017 §20.6.2).
#[test]
fn an_unsupported_type_in_a_declaration_range_is_reported_not_recursed_into() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  initial begin : blk\n",
        "    reg [$bits(chandle) - 1:0] r;\n",
        "  end\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 1, "{}", found.render());
    assert!(
        errors[0].starts_with(
            "top.sv:3:16: `$bits` requires a fixed-size bit-stream type at elaboration, and this \
             is a chandle"
        ),
        "{}",
        found.render()
    );
}

/// A `defparam` does not reach a parameter a block declares: the names a
/// block declares are local to it (IEEE 1364-2005 §9.8.1), and a defparam
/// names a parameter of a module instance (IEEE 1364-2005 §12.2.1). The
/// defparam is reported as naming no instance, and the parameter keeps the
/// value of its declaration. Icarus Verilog 13.0 applies it and Verilator
/// 5.054 stops on an internal error, which `docs/elaboration-coverage.md`
/// records.
#[test]
fn a_defparam_does_not_reach_a_parameter_of_a_block() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  parameter P = 1;\n",
        "  initial begin : blk\n",
        "    parameter N = P + 1;\n",
        "    $display(\"%m N=%0d\", N);\n",
        "  end\n",
        "endmodule\n",
        "module upper;\n",
        "  top t();\n",
        "  defparam t.blk.N = 9;\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:10:12: no instance named `t.blk.N` in the scope `upper`"],
        "{}",
        found.render()
    );
    assert_eq!(
        value_of(&found, "upper.t.blk.N"),
        Some(Const::int(2, 32, true))
    );
}

#[test]
fn block_parameters_cannot_be_written_through_assignment_targets() {
    for kind in ["parameter", "localparam"] {
        for statement in [
            "N = 2;",
            "N[0] <= 1;",
            "{r[0], N[1:0]} = 3;",
            "force N = 3;",
            "N += 1;",
            "N++;",
        ] {
            let program = format!(
                "module top;\n  initial begin : blk\n    {kind} [3:0] N = 1;\n    reg [3:0] r;\n    {statement}\n  end\nendmodule\n"
            );
            let found = systemverilog(&program);
            let column = statement.find('N').unwrap() + 5;
            assert_eq!(
                problems(&found, Severity::Error),
                [format!(
                    "top.sv:5:{column}: `N` is a {kind} and cannot be written"
                )],
                "{program}\n{}",
                found.render()
            );
            assert_eq!(found.diagnostics[0].code, Code::Assignment);
            assert!(found.has_errors());
        }
        let program = format!(
            "module top;\n  initial begin : blk\n    {kind} N = 1;\n    reg [3:0] r;\n    r[N] = N;\n  end\nendmodule\n"
        );
        let found = systemverilog(&program);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
    }
}

#[test]
fn block_parameter_names_reserve_paths_for_nested_scopes() {
    let program = concat!(
        "module top;\n",
        "  initial begin : outer\n",
        "    localparam shadow = 7;\n",
        "    parameter unnamedblk1 = 8;\n",
        "    begin\n",
        "      int x;\n",
        "      begin : shadow\n",
        "        $display(\"%m\");\n",
        "      end\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let Some(Found::Scope(outer)) = design.find("top.outer") else {
        panic!("missing outer block");
    };
    for name in ["shadow", "unnamedblk1"] {
        let parameter = design.lookup(outer, name).expect("block parameter");
        let path = design.object_path(parameter);
        assert_eq!(path, format!("top.outer.{name}"));
        assert_eq!(design.find(&path), Some(Found::Object(parameter)));
    }

    let (index, _) = design
        .scopes()
        .iter()
        .enumerate()
        .find(|(_, scope)| scope.name == "shadow")
        .expect("nested shadow block");
    let scope = iapyx::design::ScopeId::from(index as u32);
    let path = design.scope_path(scope);
    assert_eq!(path, "top.outer.unnamedblk2.shadow");
    assert_eq!(design.find(&path), Some(Found::Scope(scope)));
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    assert_eq!(
        iapyx::elab::probe::lines(files, Some("top")).unwrap(),
        [path]
    );
}

/// A parameter of a block reads its names where it is written, as a
/// declaration range does (IEEE 1800 §6.5): a variable the block declares
/// after it does not hide a parameter of the module with the same name, as
/// Icarus Verilog 13.0 reads it and Verilator 5.054 does not, and a
/// parameter the block declares after it is no name yet in iapyx and
/// Icarus Verilog 13.0. Verilator 5.054 resolves the later parameter,
/// as pinned by the forward-reference differential test.
#[test]
fn a_parameter_of_a_block_reads_the_names_declared_before_it() {
    let found = plain(concat!(
        "module top;\n",
        "  parameter W = 4;\n",
        "  initial begin : blk\n",
        "    localparam C = W + 1;\n",
        "    integer W;\n",
        "    W = 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(value_of(&found, "top.blk.C"), Some(Const::int(5, 32, true)));
    assert!(matches!(
        found.design.object(object(&found, "top.blk.W")).kind,
        ObjKind::Var
    ));

    let later_parameter = plain(concat!(
        "module top;\n",
        "  parameter W = 4;\n",
        "  initial begin : blk\n",
        "    localparam C = W + 1;\n",
        "    localparam W = 7;\n",
        "    $display(\"%m C=%0d\", C);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(
        later_parameter.diagnostics.is_empty(),
        "{}",
        later_parameter.render()
    );
    assert_eq!(
        value_of(&later_parameter, "top.blk.C"),
        Some(Const::int(5, 32, true))
    );

    let later = plain(concat!(
        "module top;\n",
        "  initial begin : blk\n",
        "    localparam A = B;\n",
        "    localparam B = 1;\n",
        "    $display(\"%m A=%0d B=%0d\", A, B);\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&later, Severity::Error),
        ["top.v:3:20: `B` is not a name this scope knows"],
        "{}",
        later.render()
    );
    assert_eq!(value_of(&later, "top.blk.B"), Some(Const::int(1, 32, true)));
}

/// A range in a block reads a name the block declares before one of the
/// module with the same name (IEEE 1800 §20.6.2, §23.9): `$bits(x)` is the
/// width of the `x` of the block.
#[test]
fn a_declaration_range_in_a_block_reads_the_names_of_the_block() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  logic [15:0] x;\n",
        "  initial begin : b\n",
        "    logic [3:0] x;\n",
        "    logic [$bits(x)-1:0] y;\n",
        "    int z [3];\n",
        "    logic [$bits(z)-1:0] w;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    for (name, ty) in [
        ("top.b.y", "logic [3:0]"),
        ("top.b.w", "logic [95:0]"),
        ("top.x", "logic [15:0]"),
    ] {
        let object = found.design.object(object(&found, name));
        assert_eq!(found.design.r#type(object.ty).to_string(), ty, "{name}");
    }
}

#[test]
fn constant_function_arguments_in_a_block_use_the_callers_declarations() {
    let program = r#"module top;
        parameter N = 2;
        logic [15:0] x;
        function automatic int same(input int n); return n; endfunction
        function automatic int scale(input int n); return n * N; endfunction
        logic [same($bits(x))-1:0] module_y;
        initial begin : b
            int N;
            logic [3:0] \x ;
            logic [same($bits(x))-1:0] y;
            logic [scale(same($bits(x)))-1:0] scaled;
            $display("%m %0d %0d", $bits(y), $bits(scaled));
        end
    endmodule"#;
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, width) in [("top.module_y", 16), ("top.b.y", 4), ("top.b.scaled", 8)] {
        let ty = found.design.object(object(&found, name)).ty;
        assert_eq!(found.design.r#type(ty).width(), Some(width), "{name}");
    }

    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    assert_eq!(
        iapyx::elab::probe::lines(files, Some("top")).unwrap(),
        ["top.b 4 8"]
    );

    let invalid = systemverilog(
        r#"module top;
        parameter N = 16;
        function automatic int same(input int n); return n; endfunction
        initial begin : b
            int N;
            logic [same(N)-1:0] y;
        end
    endmodule"#,
    );
    assert!(
        invalid
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error
                && d.message.contains("constant")
                && invalid.design.position(d.loc.unwrap()).unwrap().line == 6),
        "{}",
        invalid.render()
    );
}

/// A range and a parameter initializer use the width of the selected or
/// concatenated expression (IEEE 1800 §20.6.2).
#[test]
fn block_declarations_query_the_width_of_a_variable_expression() {
    for (operand, width) in [("P[3:0]", 4), ("{P, P}", 16)] {
        let found = systemverilog(&format!(
            "module top;\n  initial begin : b\n    bit [7:0] P;\n    localparam N = $bits({operand});\n    logic [$bits({operand})-1:0] y;\n  end\nendmodule\n"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{operand}: {}",
            found.render()
        );
        assert_eq!(
            value_of(&found, "top.b.N"),
            Some(Const::int(width, 32, true))
        );
        let ty = found.design.object(object(&found, "top.b.y")).ty;
        assert_eq!(found.design.r#type(ty).width(), Some(width));
    }
}

/// A variable declared in the header of a `for` takes its first value from
/// its initializer (IEEE 1800 §12.7.1): one without it is an error, and an
/// empty initial clause of a loop on a variable declared elsewhere is not.
#[test]
fn a_for_header_variable_requires_an_initializer() {
    let found = systemverilog("module top;\n  initial for (int i; i < 2; i++) ;\nendmodule\n");
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:2:20: a variable declared in a `for` header requires an initializer \
          (IEEE 1800 §12.7.1)"
                .to_owned()
        ],
        "{}",
        found.render()
    );
    let found = systemverilog("module top;\n  int i;\n  initial for (; i < 2; i++) ;\nendmodule\n");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
}

/// A block without a name that declares is no segment of a path, and the
/// named block inside it is found by the path it is rendered with.
#[test]
fn a_named_block_inside_an_unnamed_block_that_declares_is_found_by_its_path() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  initial begin\n",
        "    int i;\n",
        "    begin : b\n",
        "      int j;\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let Some(Found::Scope(block)) = found.design.find("top.b") else {
        panic!("no scope `top.b`: {}", found.render());
    };
    assert_eq!(found.design.scope_path(block), "top.b");
    assert_eq!(declared(&found, block), ["j"]);
    assert!(found.design.find("top.i").is_none());
}

/// Two blocks without a name that each hold a named block of one name have
/// distinct paths, and each scope and each of its objects is found by the
/// path it is rendered with. The first keeps the plain path.
#[test]
fn named_blocks_of_one_name_in_distinct_unnamed_blocks_have_distinct_paths() {
    let program = concat!(
        "module top;\n",
        "  initial begin\n",
        "    int i;\n",
        "    begin : b int first; $display(\"%m\"); end\n",
        "  end\n",
        "  initial begin\n",
        "    int j;\n",
        "    begin : b int second; $display(\"%m\"); end\n",
        "  end\n",
        "  initial #1 $finish;\n",
        "endmodule\n",
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let mut paths = Vec::new();
    for name in ["first", "second"] {
        let Some(index) = found
            .design
            .objects()
            .iter()
            .position(|object| object.name == name)
        else {
            panic!("no object `{name}`: {}", found.render());
        };
        let id = iapyx::design::ObjectId::from(index as u32);
        let path = found.design.object_path(id);
        assert!(
            matches!(found.design.find(&path), Some(Found::Object(again)) if again == id),
            "{path}"
        );
        let scope = found.design.object(id).scope;
        let scope_path = found.design.scope_path(scope);
        assert!(
            matches!(found.design.find(&scope_path), Some(Found::Scope(again)) if again == scope),
            "{scope_path}"
        );
        paths.push(path);
    }
    assert_eq!(paths[0], "top.b.first");
    assert_ne!(paths[0], paths[1]);
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    let lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_ne!(lines[0], lines[1]);
    assert_eq!(lines[0], "top.b");
}

/// A named block directly in a named scope owns the plain path even when a
/// block of the same name nested in a block without a name comes first, and
/// the path finds that block and its variable, not the other's.
#[test]
fn a_direct_named_block_is_found_by_its_path_after_an_indirect_one_of_its_name() {
    let program = concat!(
        "module top;\n",
        "  initial begin : outer\n",
        "    begin int i; begin : b int v; v = 1; $display(\"%m %0d\", v); end end\n",
        "    begin : b int v; v = 2; $display(\"%m %0d\", v); end\n",
        "  end\n",
        "endmodule\n",
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let mut seen = Vec::new();
    for (index, scope) in design.scopes().iter().enumerate() {
        if scope.name != "b" {
            continue;
        }
        let id = iapyx::design::ScopeId::from(index as u32);
        let path = design.scope_path(id);
        assert!(
            matches!(design.find(&path), Some(Found::Scope(again)) if again == id),
            "{path}"
        );
        let v = design.lookup(id, "v").expect("v");
        let v_path = design.object_path(v);
        assert!(
            matches!(design.find(&v_path), Some(Found::Object(again)) if again == v),
            "{v_path}"
        );
        seen.push(path);
    }
    seen.sort();
    assert_eq!(seen, ["top.outer.b", "top.outer.unnamedblk1.b"]);
}

#[test]
fn anonymous_block_paths_skip_explicit_names_in_the_enclosing_scope() {
    let program = r#"module child; int x; endmodule
        module top;
            child unnamedblk2();
            int unnamedblk4;
            assign unnamedblk5 = 1'b0;
            initial begin
                int x;
                begin : b $display("%m"); end
            end
            initial begin : unnamedblk1 int x; end
            initial begin : b $display("%m"); end
            initial for (int x = 0; x < 1; x++) ;
        endmodule"#;
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let mut paths = Vec::new();
    for (i, _) in design
        .objects()
        .iter()
        .enumerate()
        .filter(|(_, obj)| obj.name == "x")
    {
        let id = iapyx::design::ObjectId::from(i as u32);
        let path = design.object_path(id);
        assert_eq!(design.find(&path), Some(Found::Object(id)), "{path}");
        paths.push(path);
    }
    paths.sort();
    assert_eq!(
        paths,
        [
            "top.unnamedblk1.x",
            "top.unnamedblk2.x",
            "top.unnamedblk3.x",
            "top.unnamedblk6.x"
        ]
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    let lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    assert_eq!(lines, ["top.unnamedblk3.b", "top.b"]);
    for path in lines {
        let Some(Found::Scope(scope)) = design.find(&path) else {
            panic!("{path}")
        };
        assert_eq!(design.scope_path(scope), path);
    }
}

/// The variables of two blocks without a name have distinct paths under the
/// `unnamedblk<n>` segment of their block, and each is found by its path.
#[test]
fn variables_of_blocks_without_a_name_have_paths_that_find_them() {
    let program = concat!(
        "module top;\n",
        "  initial begin int i; $display(\"%m\"); end\n",
        "  initial begin int i; $display(\"%m\"); end\n",
        "  initial for (int k = 0; k < 1; k++) $display(\"%m\");\n",
        "endmodule\n",
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let mut paths = Vec::new();
    for (index, object) in design.objects().iter().enumerate() {
        if !["i", "k"].contains(&object.name.as_ref()) {
            continue;
        }
        let id = iapyx::design::ObjectId::from(index as u32);
        let path = design.object_path(id);
        assert!(path.starts_with("top.unnamedblk"), "{path}");
        assert!(
            matches!(design.find(&path), Some(Found::Object(again)) if again == id),
            "{path}"
        );
        paths.push(path);
    }
    assert_eq!(paths.len(), 3, "{paths:?}");
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 3, "{paths:?}");
}

/// A block named like a child instance, or like a variable of the module,
/// inside a block that declares does not take the path of that instance or
/// variable: each block, instance and variable is found by its own path, and
/// the probe prints the block's resulting path.
#[test]
fn a_nested_block_does_not_take_the_path_of_an_instance_or_a_module_variable() {
    let program = concat!(
        "module child;\n  int v;\nendmodule\n",
        "module top;\n",
        "  int status;\n",
        "  child u();\n",
        "  initial begin\n",
        "    int i;\n",
        "    begin : u int v; $display(\"%m\"); end\n",
        "    begin : status int w; $display(\"%m\"); end\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    let mut blocks = Vec::new();
    for (index, scope) in design.scopes().iter().enumerate() {
        if scope.name != "u" && scope.name != "status" {
            continue;
        }
        let id = iapyx::design::ScopeId::from(index as u32);
        let path = design.scope_path(id);
        if path == "top.u" {
            // The child instance keeps its path.
            assert!(
                matches!(design.find(&path), Some(Found::Instance(_))),
                "{path}"
            );
            continue;
        }
        assert!(
            matches!(design.find(&path), Some(Found::Scope(again)) if again == id),
            "{path}"
        );
        blocks.push(path);
    }
    blocks.sort();
    assert_eq!(blocks, ["top.unnamedblk1.status", "top.unnamedblk1.u"]);
    let mut variables = Vec::new();
    for (index, object) in design.objects().iter().enumerate() {
        if !["v", "w", "status"].contains(&object.name.as_ref()) {
            continue;
        }
        let id = iapyx::design::ObjectId::from(index as u32);
        let path = design.object_path(id);
        assert!(
            matches!(design.find(&path), Some(Found::Object(again)) if again == id),
            "{path}"
        );
        variables.push(path);
    }
    variables.sort();
    assert_eq!(
        variables,
        [
            "top.status",
            "top.u.v",
            "top.unnamedblk1.status.w",
            "top.unnamedblk1.u.v",
        ]
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    let lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    assert_eq!(lines, ["top.unnamedblk1.u", "top.unnamedblk1.status"]);
}

/// The bounds of a block variable are read where it is declared: a variable
/// of a block nested in the one that declares it does not change them
/// (IEEE 1800 §6.20, §23.9). Both references print `4` for each display.
#[test]
fn a_probe_reads_the_dimensions_of_a_block_variable_where_it_is_declared() {
    for declaration in ["logic [$bits(x)-1:0] y;", "bit y [$bits(x)];"] {
        let program = format!(
            "module top;\n  initial begin : outer_b\n    bit [3:0] x;\n    {declaration}\n    $display(\"%m %0d\", $bits(y));\n    begin : inner_b\n      bit [7:0] x;\n      $display(\"%m %0d\", $bits(y));\n    end\n    $finish;\n  end\nendmodule\n"
        );
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&program),
        )];
        let lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
        assert_eq!(lines.len(), 2, "{declaration}: {lines:?}");
        assert!(lines[0].ends_with(" 4"), "{declaration}: {lines:?}");
        assert!(lines[1].ends_with(" 4"), "{declaration}: {lines:?}");
    }
}

/// A probe reads a name in the scope it is written in: a variable a block
/// declares hides the parameter of the module with its name.
#[test]
fn a_display_probe_reads_the_names_of_the_blocks_around_it() {
    let program = concat!(
        "module top;\n",
        "  parameter P = 3;\n",
        "  initial begin : b\n",
        "    bit [7:0] P;\n",
        "    $display(\"%m %0d\", $bits(P));\n",
        "  end\n",
        "  initial for (byte P = 0; P < 1; P++) $display(\"%m %0d\", $bits(P));\n",
        "  initial $display(\"%m %0d\", $bits(P));\n",
        "endmodule\n",
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    let mut lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    lines.sort();
    assert_eq!(lines, ["top 32", "top 8", "top.b 8"]);
}

#[test]
fn a_display_probe_resolves_a_cast_width_in_its_procedural_block() {
    let probe = |declaration| {
        let source = format!(
            r#"module top;
                localparam W = 4;
                initial begin : b
                    {declaration}
                    $display("%m %0d", W'(8'hAB));
                end
            endmodule"#
        );
        block_probe(&source)
    };
    assert_eq!(probe("localparam W = 2;").unwrap(), ["top.b 3"]);
    assert!(probe("localparam W = MISSING;").is_err());
    assert_eq!(
        probe("integer W;").unwrap_err(),
        "`W` is a variable: a constant expression may only read parameters, \
         localparams, specparams, genvars and the members of enums"
    );
}

/// A `$display` probe reads a mathematical function or a conversion in the
/// scope of the process it stands in, as the typing layer reads it in a
/// parameter initializer (#524): of a parameter of the module and of a
/// parameter of a block around the call (IEEE 1364-2005 §9.8.1), with an
/// unknown bit of an integral argument reading 0 (§4.8.2). A call neither
/// layer reads fails the probe with the same words.
#[test]
fn a_display_probe_reads_the_mathematical_functions_and_the_conversions() {
    let program = concat!(
        "module top;\n",
        "  parameter real R = 2.5;\n",
        "  localparam X = 4'bx010;\n",
        "  initial begin : b\n",
        "    localparam real L = 1.5;\n",
        "    $display(\"%m %0d %0d %0d %0d\", $rtoi($ln(R) * 1000), $itor(X), $rtoi($floor(L)), $realtobits(1.5));\n",
        "  end\n",
        "  initial $display(\"%m %0d %0d\", $bitstoreal($realtobits(X)), $ln(\"A\"));\n",
        "endmodule\n",
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    let mut lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    lines.sort();
    assert_eq!(lines, ["top 2 4", "top.b 916 2 1 4609434218613702656"]);
    for (declarations, call, message) in [
        (
            "localparam string S = \"ab\";",
            "$ln(S)",
            "`$ln` needs an integral or a real argument, and this is a string",
        ),
        (
            "localparam real R = 2.5;",
            "$itor(R)",
            "`$itor` needs an integral argument, and this is a real",
        ),
        (
            "parameter type T = logic [3:0];",
            "$rtoi(T)",
            "`$rtoi` needs an integral or a real argument, and this is a type",
        ),
    ] {
        let program = format!(
            "module top;\n  {declarations}\n  initial $display(\"%m %0d\", {call});\nendmodule\n"
        );
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&program),
        )];
        let lines = iapyx::elab::probe::lines(files, Some("top"));
        let shown = format!("{lines:?}");
        assert!(shown.contains(message), "{call}: {shown}");
    }
}

/// A `$display` probe is a process expression, so a mathematical function or
/// a conversion in it reads the value of a specparam, as a concatenation of
/// the same name does, and as the call reads it whether or not a concatenation
/// stands inside it (IEEE 1364-2005 §4.10.3, §17.4).
#[test]
fn a_display_probe_reads_a_specparam_inside_a_mathematical_function_or_a_conversion() {
    for (specparam, operand, expected) in [
        ("SP = 2.5", "$rtoi(SP)", "top 2"),
        ("SP = 8'd9", "$rtoi({SP})", "top 9"),
        ("SP = 8'd9", "{SP}", "top 9"),
        ("SP = 8'd9", "SP", "top 9"),
    ] {
        let program = format!(
            "module top;\n  specparam {specparam};\n  initial $display(\"%m %0d\", {operand});\nendmodule\n"
        );
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&program),
        )];
        let lines = iapyx::elab::probe::lines(files, Some("top"));
        assert_eq!(lines, Ok(vec![expected.to_string()]), "{operand}");
    }
}

/// A `$display` probe reads the bit-vector queries and `$countbits` through
/// the typing layer's evaluator, as a parameter initializer does (IEEE
/// 1800-2017 §20.9): of a parameter of the instance, and of a parameter a
/// block around the call declares, which hides it (§6.20).
#[test]
fn a_display_probe_reads_the_bit_vector_queries_of_the_parameters_around_it() {
    let program = concat!(
        "module top;\n",
        "  localparam [7:0] V = 8'b1xz0_1010;\n",
        "  initial begin : b\n",
        "    localparam [3:0] V = 4'b1010;\n",
        "    $display(\"%m %0d %0d %0d\", $countones(V), $countbits(V, '1, 'x), $isunknown(V));\n",
        "  end\n",
        "  initial $display(\"%m %0d %0d %0d\", $countones(V), $countbits(V, '1, 'x), $isunknown(V));\n",
        "endmodule\n",
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(program),
    )];
    let mut lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    lines.sort();
    // Three ones, one `x` and one `z` in the parameter of the instance;
    // two ones and nothing unknown in the parameter of the block.
    assert_eq!(lines, ["top 3 4 1", "top.b 2 2 0"]);
    let mixed = program.replace("$countones(V)", "$rtoi($itor($countones(V)))");
    let mut lines = block_probe(&mixed).unwrap();
    lines.sort();
    assert_eq!(lines, ["top 3 4 1", "top.b 2 2 0"]);
}

/// A process can read a specparam after its declaration (IEEE 1364-2005
/// §3.12), including as the value or a control bit of a §20.9 query.
#[test]
fn bit_query_probe_reads_visible_specparams() {
    let display = r#"initial $display("%m %0d %0d", $countones(S), $countbits(3, S));"#;
    let declaration = "specparam [3:0] S = 7;";
    let source = format!("module top; {declaration} {display} endmodule");
    assert_eq!(block_probe(&source).unwrap(), ["top 3 2"]);

    let source = format!("module top; {display} {declaration} endmodule");
    assert_eq!(
        block_probe(&source).unwrap_err(),
        "`S` is used before its specparam declaration"
    );
}

/// A nested `$bits` reads the declared type of the nearest variable,
/// including a variable that shadows a module parameter (§20.6.2).
#[test]
fn bit_query_probe_reads_a_block_variables_width() {
    let source = r#"module top;
        parameter int v = 0;
        initial begin : b
            logic [6:0] x;
            logic [$bits(x)-1:0] v;
            begin : inner_b
                logic [1:0] x;
                $display("%m %0d", $countones($bits(v)));
            end
        end
    endmodule"#;
    assert_eq!(block_probe(source).unwrap(), ["top.b.inner_b 3"]);
    // A hierarchy probe also visits blocks inside statements that the full
    // design does not lower. The bounds still belong to the declaring block.
    let partial = source
        .replace("initial begin", "initial randcase 1: begin")
        .replace("    endmodule", "    endcase endmodule");
    assert_eq!(block_probe(&partial).unwrap(), ["top.b.inner_b 3"]);
    // The scope a `foreach` opens for its loop variables has no name, so
    // the blocks of its statement keep their paths.
    let looped = source.replace("initial begin", "int a[1]; initial foreach (a[i]) begin");
    assert_eq!(block_probe(&looped).unwrap(), ["top.b.inner_b 3"]);
}

/// A bit query cannot read through the hierarchy (§6.20.2, §11.2.1).
/// Report the whole path, including its selects, at either entry point.
#[test]
fn bit_queries_report_hierarchical_operands_and_controls() {
    let modules = "module leaf; localparam logic [7:0] L = 7;
        function automatic int bits_set(); return L; endfunction
        localparam N = bits_set();
        endmodule\nmodule top; leaf l();";
    for (query, path) in [
        ("$countones(l.L)", "l.L"),
        ("$onehot(l.L[3:0])", "l.L[3:0]"),
        ("$onehot0(top.l.L)", "top.l.L"),
        ("$countones(top.l.bits_set())", "top.l.bits_set"),
        ("1 ? 7 : $isunknown(l.L)", "l.L"),
        ("$countbits(8'hff, l.L[0])", "l.L[0]"),
    ] {
        let expected = format!(
            "`{path}` is a hierarchical name: a constant expression reads none \
             (IEEE 1800-2017 §6.20.2, §11.2.1)"
        );
        let found = systemverilog(&format!("{modules} localparam Q = {query}; endmodule"));
        let [error] = found.diagnostics.as_slice() else {
            panic!("{query}: {}", found.render())
        };
        assert_eq!(error.code, Code::Parameter, "{query}");
        assert_eq!(error.message, expected, "{query}");
        assert_eq!(found.design.sources().text(error.loc.unwrap()), Some(path));

        let probe = format!(r#"{modules} initial $display("%m %0d", {query}); endmodule"#);
        assert_eq!(block_probe(&probe).unwrap_err(), expected, "{query}");
    }
    // The same spelling selects a struct member inside a function whose
    // local shadows the instance. A dot in an escaped identifier is literal.
    let source = format!(
        r#"{modules}
        localparam \l.L = 7;
        localparam string S = "abc";
        function automatic int f();
            struct packed {{ logic [3:0] L; }} l;
            l = 7;
            return l.L;
        endfunction
        initial $display("%m %0d %0d %0d", $countones(f()), $countones(\l.L ), $countones(S.len()));
        endmodule"#
    );
    assert_eq!(block_probe(&source).unwrap(), ["top 3 3 2"]);
}

/// A known conditional selects the value reads of its chosen arm
/// (§11.4.11), including when a §20.9 query contains it or is contained
/// by it. Both arms are still typed, including the query's operand.
#[test]
fn bit_query_requires_constant_values_only_in_selected_arms() {
    for (skipped, selected, expected) in [
        ("1 ? 7 : $countones(v)", "0 ? 7 : $countones(v)", 7),
        ("$onehot(1 ? 1 : v)", "$onehot(0 ? 1 : v)", 1),
        ("1 ? 7 : $countbits(3, v)", "0 ? 7 : $countbits(3, v)", 7),
        ("$countbits(3, 1 ? 1 : v)", "$countbits(3, 0 ? 1 : v)", 2),
        ("1 ? 7 : $isunknown(P[v])", "0 ? 7 : $isunknown(P[v])", 7),
        (
            "{1 ? 7 : $countones(v), 1'b0}",
            "{0 ? 7 : $countones(v), 1'b0}",
            14,
        ),
    ] {
        let source = format!(
            "module top; logic v; localparam P = 3; localparam int X = {skipped}; endmodule"
        );
        let found = systemverilog(&source);
        assert!(
            found.diagnostics.is_empty(),
            "{skipped}: {}",
            found.render()
        );
        assert_eq!(
            top_parameter(&found, "X"),
            Some(Const::int(expected, 32, true))
        );

        let probe = format!(
            r#"module top; logic v; localparam P = 3;
                initial $display("%m %0d", {skipped});
            endmodule"#
        );
        assert_eq!(block_probe(&probe).unwrap(), [format!("top {expected}")]);

        let source =
            format!("module top; logic v; localparam P = 3; localparam X = {selected}; endmodule");
        let found = systemverilog(&source);
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| error.contains("`v` is a variable")),
            "{selected}: {}",
            found.render()
        );
    }
    let found = systemverilog(
        "module top; logic [6:0] v; localparam X = 1 ? 7 : $onehot0($bits(v)); endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
}

/// A type parameter is not a value or a control bit (§20.9). Report its
/// use at the argument whether or not the call is evaluated.
#[test]
fn bit_query_rejects_a_type_parameter_at_the_argument() {
    for (call, reason) in [
        ("$countones(T)", "requires a bit-stream expression"),
        ("$countbits(T, 1)", "requires a bit-stream expression"),
        ("$countbits(3, T)", "requires a control bit"),
    ] {
        for expression in [call.to_owned(), format!("1 ? 7 : {call}")] {
            let source = format!(
                "module top; localparam type T = int; localparam X = {expression}; endmodule"
            );
            let found = systemverilog(&source);
            let [error] = found.diagnostics.as_slice() else {
                panic!("{source}: {}", found.render())
            };
            assert_eq!(error.severity, Severity::Error);
            assert!(error.message.contains(reason), "{}", found.render());
            assert_eq!(
                found.design.sources().text(error.loc.unwrap()),
                Some("T"),
                "{}",
                found.render()
            );
        }
    }
}

/// Inlining the operand of a bit query preserves the value it had as a
/// parameter, including casts with expression sizes and numeric conversions.
#[test]
fn bit_query_inline_operands_agree_with_parameters() {
    for (operand, expected) in [
        ("(W)'(3)", 2),
        ("W'(3)", 2),
        ("(W+1)'(7)", 3),
        ("$rtoi($itor(4'bx011))", 2),
        ("$rtoi($itor(4'bz011))", 2),
        ("$rtoi($itor(4))", 1),
        ("$realtobits(4'bx011)", 2),
    ] {
        let source = format!(
            r#"module top;
            localparam W = 4;
            localparam V = {operand};
            localparam A = $countones(V), B = $countones({operand});
            initial $display("%m %0d %0d", A, B);
        endmodule"#
        );
        let found = systemverilog(&source);
        assert!(
            found.diagnostics.is_empty(),
            "{operand}: {}",
            found.render()
        );
        for name in ["A", "B"] {
            assert_eq!(
                top_parameter(&found, name),
                Some(Const::int(expected, 32, true)),
                "{operand}: {name}"
            );
        }
        let probe = source.replace(
            r#"$display("%m %0d %0d", A, B)"#,
            &format!(r#"$display("%m %0d %0d", $countones(V), $countones({operand}))"#),
        );
        assert_eq!(
            block_probe(&probe).unwrap(),
            [format!("top {expected} {expected}")]
        );
    }
    let source = "module top; localparam Q = $countones($rtoi($itor(3.7))); endmodule";
    let found = systemverilog(source);
    assert!(problems(&found, Severity::Error)
        .iter()
        .any(|error| error.contains("`$itor` needs an integral argument, and this is a real")));
    let probe =
        r#"module top; initial $display("%m %0d", $countones($rtoi($itor(3.7)))); endmodule"#;
    assert!(block_probe(probe)
        .unwrap_err()
        .contains("`$itor` needs an integral argument, and this is a real"));
}

#[test]
fn bit_query_does_not_evaluate_an_untaken_array_query_dimension() {
    let declarations = r#"localparam logic [7:0] V = 8'h5a;
        function automatic int dim(input int n);
            if (n == 0) return 1;
            return dim(n-1);
        endfunction"#;
    let source = format!(
        r#"module top; {declarations}
        localparam Q = 1 ? 7 : $countones($size(V, dim(70)));
        initial $display("%m %0d", Q);
    endmodule"#
    );
    let found = systemverilog(&source);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let probe = source.replace(
        r#"$display("%m %0d", Q)"#,
        r#"$display("%m %0d", 1 ? 7 : $countones($size(V, dim(70))))"#,
    );
    assert_eq!(block_probe(&probe).unwrap(), ["top 7"]);
    for argument in ["dim(1, 2)", "v", "1.5", "0"] {
        let source = format!("module top; {declarations} logic v; localparam Q = 1 ? 7 : $countones($size(V, {argument})); endmodule");
        let found = systemverilog(&source);
        assert!(found.has_errors(), "{argument}: {}", found.render());
    }
    let taken = format!(
        "module top; {declarations} localparam Q = $countones($size(V, dim(70))); endmodule"
    );
    assert!(systemverilog(&taken).has_errors());
}

#[test]
fn bit_query_rejects_an_atom_type_with_a_packed_range() {
    for query in ["$bits(int [3:0])", "$size(int [3:0])"] {
        for expression in [
            format!("$countones({query})"),
            format!("1 ? 7 : $countones({query})"),
        ] {
            let source = format!("module top; localparam Q = {expression}; endmodule");
            let found = systemverilog(&source);
            assert!(
                problems(&found, Severity::Error)
                    .iter()
                    .any(|error| error.contains("`int` takes no range")),
                "{expression}: {}",
                found.render()
            );
            let probe =
                format!(r#"module top; initial $display("%m %0d", {expression}); endmodule"#);
            assert!(block_probe(&probe)
                .unwrap_err()
                .contains("`int` takes no range"));
        }
    }
}

/// A `$display` probe reads `$bits` of a block variable, alone, selected
/// and concatenated, by the typing layer over the scope of the call, as a
/// parameter initializer does (IEEE 1800 §20.6.2, §11.2.1): the declared
/// type gives the width, and a select or a concatenation another one.
#[test]
fn a_display_probe_reads_bits_of_a_block_variable_alone_selected_and_concatenated() {
    for (operand, bits) in [("P", 8), ("P[3:0]", 4), ("{P, P}", 16)] {
        let program = format!(
            "module top;\n  initial begin : b\n    bit [7:0] P;\n    $display(\"%m %0d\", $bits({operand}));\n  end\nendmodule\n"
        );
        let found = systemverilog(&program);
        assert!(
            found.diagnostics.is_empty(),
            "{operand}: {}",
            found.render()
        );
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&program),
        )];
        assert_eq!(
            iapyx::elab::probe::lines(files, Some("top")),
            Ok(vec![format!("top.b {bits}")]),
            "{operand}"
        );
    }
}

/// A concatenation in a probe is read by the typing layer over the scope
/// the call stands in, as a name in it is read by the plan: a parameter and
/// a specparam of the module give their values, a parameter a block around
/// the call declares hides the parameter of the module and gives the value
/// of the instance, a specparam the call precedes is refused, and a
/// variable a block declares hides the name and is no constant.
#[test]
fn a_display_probe_reads_a_concatenation_in_the_scope_of_the_call() {
    for (program, expected) in [
        (
            concat!(
                "module top;\n",
                "  specparam [3:0] D = 3;\n",
                "  localparam [7:0] B = 8'hA5;\n",
                "  initial $display(\"%m %0d %0d %0d\", {D, 4'hF}, { {0{B}}, B }, 1 ? D : 0);\n",
                "endmodule\n",
            ),
            Ok(vec!["top 63 165 3".to_owned()]),
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P = 1;\n",
                "  initial begin : b\n",
                "    localparam bit [3:0] P = 5;\n",
                "    $display(\"%m %0d %0d\", {P, P}, P == 5 ? P : 0);\n",
                "  end\n",
                "endmodule\n",
            ),
            Ok(vec!["top.b 85 5".to_owned()]),
        ),
        (
            concat!(
                "module top;\n",
                "  initial $display(\"%m %0d\", {D, 4'hF});\n",
                "  specparam [3:0] D = 3;\n",
                "endmodule\n",
            ),
            Err("`D` is used before its specparam declaration".to_owned()),
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P = 1;\n",
                "  initial begin : b\n",
                "    int P;\n",
                "    $display(\"%m %0d\", {P, 4'h0});\n",
                "  end\n",
                "endmodule\n",
            ),
            Err(
                "`P` is a variable: a constant expression may only read parameters, localparams, \
                 specparams, genvars and the members of enums"
                    .to_owned(),
            ),
        ),
    ] {
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(program),
        )];
        assert_eq!(
            iapyx::elab::probe::lines(files, Some("top")),
            expected,
            "{program}"
        );
    }
}

/// `inside` with a string and a `case` with a string selector are forms
/// Verilator 5.054 reads and Icarus Verilog 13.0 does not (it reads no
/// `inside` and aborts on the `case`). Both are read by the typing layer's
/// evaluator, which runs a constant function and, since #526, the
/// initializer of a parameter too: `inside` compares its left operand with
/// each candidate by `==` (IEEE 1800-2017 §11.4.13), a string among them,
/// and the `case` takes the first arm that matches (§12.5).
#[test]
fn a_string_in_bits_inside_and_case_is_read_in_an_initializer_and_in_a_constant_function() {
    for (declarations, expression) in [
        (
            "localparam string S = \"ab\";\n  ",
            "S inside {\"ab\", \"c\"}",
        ),
        ("", "8'h61 inside {\"a\", 8'h62}"),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  {declarations}localparam B = {expression};\nendmodule\n"
        ));
        assert!(
            problems(&found, Severity::Error).is_empty(),
            "`{expression}`: {}",
            found.render()
        );
        assert!(found.design.is_complete(), "`{expression}`");
        assert_eq!(
            top_parameter(&found, "B"),
            Some(Const::int(1, 1, false)),
            "`{expression}` as a parameter"
        );
    }

    // In a constant function each is read: 8 for each character, by `==`
    // and by the first arm that matches.
    let found = systemverilog(
        "module top;\n  localparam string S = \"ab\";\n  function automatic int f(input string s);\n    return $bits(s);\n  endfunction\n  function automatic int g(input string s);\n    return s inside {\"c\", \"ab\"};\n  endfunction\n  function automatic int h(input string s);\n    case (s)\n      \"zz\": return 9;\n      \"ab\": return 1;\n      default: return 0;\n    endcase\n  endfunction\n  localparam N = f(S);\n  localparam B = g(S);\n  localparam C = h(S);\nendmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "N"), Some(Const::int(16, 32, true)));
    assert_eq!(top_parameter(&found, "B"), Some(Const::int(1, 32, true)));
    assert_eq!(top_parameter(&found, "C"), Some(Const::int(1, 32, true)));
}

/// An `inside` expression (IEEE 1800-2017 §11.4.13) and a streaming
/// concatenation (§11.4.14) are the typing evaluator's reading wherever
/// elaboration reads a constant (#526): a parameter initializer, a range
/// bound, a generate condition, a case selector, a loop limit and a defparam
/// value. Until #526 the elaborator reported each as not elaborated yet
/// where it stood alone, and read it only inside an operator or a constant
/// function. Verilator 5.054 prints 0 for `parameter PROBE = P inside {1,
/// 2}` with `P = 8`, 1 for `8 inside {1, [7:9]}`, 165 for `{>>{V}}` and 90
/// for `{<<4{V}}` with `V = 8'hA5`; Icarus Verilog 13.0 reads no `inside`.
#[test]
fn inside_and_streaming_concatenation_are_read_where_a_constant_is_read() {
    let found = systemverilog(concat!(
        "module child; parameter Q = 0; parameter [7:0] R = 0; endmodule\n",
        "module top;\n",
        "  localparam [7:0] V = 8'hA5;\n",
        "  localparam A = 8 inside {1, [7:9]};\n",
        "  localparam B = {<<4{V}};\n",
        "  wire [0:(1'b1 inside {1'b1})] w;\n",
        "  wire [{<<2{2'b11}}:0] s;\n",
        "  generate if (V inside {8'hA5}) begin : g wire g1; end endgenerate\n",
        "  generate case (8'hA5 inside {8'hA5}) 1: begin : t wire t1; end endcase endgenerate\n",
        "  genvar i;\n",
        "  generate for (i = 0; i < (8 inside {1, 8}); i += 1) begin : f wire f1; end endgenerate\n",
        "  child u ();\n",
        "  defparam u.R = {<<4{8'hA5}};\n",
        "endmodule\n",
    ));
    assert!(
        problems(&found, Severity::Error).is_empty(),
        "{}",
        found.render()
    );
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(top_parameter(&found, "A"), Some(Const::int(1, 1, false)));
    assert_eq!(top_parameter(&found, "B"), Some(Const::int(0x5A, 8, false)));
    // The bounds as they are declared: `[0:1]` and `[3:0]`.
    for (name, bound) in [("top.w", Dim::new(0, 1)), ("top.s", Dim::new(3, 0))] {
        let ty = found
            .design
            .r#type(found.design.object(object(&found, name)).ty);
        assert_eq!(ty.packed, [bound], "{name}");
    }
    for path in ["top.g", "top.t", "top.f[0]"] {
        assert!(found.design.find(path).is_some(), "{path}");
    }
    assert!(found.design.find("top.f[1]").is_none());
    assert_eq!(
        top_parameter(&found, "u.R"),
        Some(Const::int(0x5A, 8, false)),
        "a defparam value"
    );
}

/// A `matches` expression (IEEE 1800-2017 §11.4.13), an assignment pattern
/// (§10.9) and `type(...)` as a value (§6.23) are refused by the typing
/// layer's evaluator, in its words, wherever elaboration reads a constant
/// (#526). Icarus Verilog 13.0 and Verilator 5.054 reject each too. The two
/// layers gave them different words; a parameter initializer, a range bound
/// and a generate condition now take the typing layer's.
#[test]
fn matches_patterns_and_a_type_as_a_value_are_refused_in_the_typing_layers_words() {
    use iapyx::typing::{Diagnostics, Evaluator};

    let declarations = "localparam P = 8; ";
    for (expression, message, initializer) in [
        (
            "P matches 8",
            "a `matches` expression is not supported yet",
            None,
        ),
        (
            // A parameter initializer is read by the parameter's own reader
            // of patterns, which says the parameter takes none.
            "'{1, 2}",
            "an assignment pattern is not supported yet",
            Some(
                "the parameter `B` of `top` takes no assignment pattern: a pattern gives values to \
                 the elements of an unpacked array, a packed array, a vector or an integer atom \
                 type",
            ),
        ),
        (
            "type(P)",
            "`type ( expression )` is a type, not a value: it is compared with another `type ( \
             expression )` by `==` or `!=`",
            None,
        ),
    ] {
        // The typing layer's own words for the expression.
        let scope = typing::scope_of_sv(declarations);
        let mut diagnostics = Diagnostics::new();
        let own =
            Evaluator::new(&scope, &mut diagnostics).evaluate(&typing::expr_sv(expression), None);
        assert_eq!(own, None, "`{expression}` in the typing layer");
        assert_eq!(
            diagnostics.messages(),
            [message.to_owned()],
            "`{expression}` in the typing layer"
        );
        // An unsupported construct is reported under the section of the
        // expression that writes it.
        let elaborated = match message.strip_suffix(" is not supported yet") {
            Some(what) => format!(
                "{what} (IEEE 1364-2005 §5.4; IEEE 1800 clause 11) is not elaborated yet"
            ),
            None => message.to_owned(),
        };

        // The words elaboration gives, where a constant stands alone.
        let mut places = vec![
            (format!("wire [{expression}:0] w;"), "a range bound", elaborated.clone()),
            (
                format!("generate if ({expression}) begin : g wire w1; end endgenerate"),
                "a generate condition",
                elaborated.clone(),
            ),
        ];
        places.push((
            format!("localparam B = {expression};"),
            "a parameter initializer",
            initializer.unwrap_or(&elaborated).to_owned(),
        ));
        for (item, statement, expected) in places {
            let found = systemverilog(&format!(
                "module top;\n  {declarations}{item}\nendmodule\n"
            ));
            let reported = problems(&found, Severity::Error);
            let [diagnostic] = reported.as_slice() else {
                panic!("{statement} `{expression}`: {}", found.render())
            };
            assert!(
                diagnostic.ends_with(&expected),
                "{statement} `{expression}`: {diagnostic}"
            );
            let [at] = found.diagnostics.as_slice() else {
                panic!("{}", found.render())
            };
            assert_eq!(
                found
                    .design
                    .sources()
                    .text(at.loc.unwrap())
                    .map(str::to_owned),
                Some(expression.to_owned()),
                "{statement} `{expression}`"
            );
        }
    }
}

#[test]
fn block_prefix_labels_name_the_scope_and_the_disable_target() {
    for (open, close) in [("begin", "end"), ("fork", "join")] {
        let source = format!(
            r#"module top;
                initial x: {open}
                    int v;
                    $display("%m %0d", $bits(v));
                    disable x;
                {close}
                initial begin int n; end
            endmodule"#
        );
        let both = source.replace(&format!("x: {open}"), &format!("x: {open} : y"));
        assert!(Language::SystemVerilog
            .parse(&both)
            .render("top.sv")
            .contains("both a statement label and a block name"));
        let found = systemverilog(&source);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert_eq!(
            found.design.object_path(object(&found, "top.x.v")),
            "top.x.v"
        );
        assert!(found.design.find("top.unnamedblk1.n").is_some());
        let block = procedural(&found, "top", 0).1;
        let disable = stmt(&found, block).children()[1];
        assert!(
            matches!(stmt(&found, disable).kind, StmtKind::Disable { target: Some(id), .. } if id == block)
        );
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&source),
        )];
        assert_eq!(
            iapyx::elab::probe::lines(files, Some("top")).unwrap(),
            ["top.x 32"]
        );
    }
}

#[test]
fn block_closing_labels_must_match_the_opening_name() {
    for (open, close) in [
        ("begin", "end"),
        ("fork", "join"),
        ("fork", "join_any"),
        ("fork", "join_none"),
    ] {
        for opening in [open.to_owned(), format!("{open} : a"), format!("a: {open}")] {
            let source = format!("module top; initial {opening} int v; {close} : other endmodule");
            let found = systemverilog(&source);
            let [error] = found.diagnostics.as_slice() else {
                panic!(
                    "expected one closing label error for {source}: {}",
                    found.render()
                );
            };
            assert_eq!(error.code, Code::Syntax);
            let reason = if opening == open {
                "requires a named block"
            } else {
                "does not match"
            };
            assert!(error.message.contains(reason), "{}", found.render());
            assert_eq!(
                found.design.sources().text(error.loc.unwrap()),
                Some("other")
            );
            assert!(found.design.find("top.other").is_none());
            if opening != open {
                let matching = source.replace(": other", r": \a ");
                let found = systemverilog(&matching);
                assert!(found.diagnostics.is_empty(), "{}", found.render());
                object(&found, "top.a.v");
            }
        }
    }
}

#[test]
fn labeled_control_statements_keep_distinct_paths_for_their_blocks() {
    let source = r#"module top;
        event ready;
        initial begin
            left: if (1) begin : body
                int v;
                $display("%m %0d", $bits(v));
            end
            right: repeat (1) begin : body
                byte v;
                $display("%m %0d", $bits(v));
            end
            choices: case (1)
                1: begin : body int v; end
                default: ;
            endcase
            conditional_loop: while (0) begin : body int v; end
            infinite_loop: forever begin : body int v; end
            waited: wait (1) begin : body int v; end
            delayed: #1 begin : body int v; end
            triggered: @(ready) begin : body int v; end
        end
    endmodule"#;
    let found = systemverilog(source);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    assert!(design.is_complete());
    let mut paths = Vec::new();
    for (index, _) in design
        .objects()
        .iter()
        .enumerate()
        .filter(|(_, object)| object.name == "v")
    {
        let id = iapyx::design::ObjectId::from(index as u32);
        let path = design.object_path(id);
        assert_eq!(design.find(&path), Some(Found::Object(id)), "{path}");
        paths.push(path);
    }
    assert_eq!(
        paths,
        [
            "top.left.body.v",
            "top.right.body.v",
            "top.choices.body.v",
            "top.conditional_loop.body.v",
            "top.infinite_loop.body.v",
            "top.waited.body.v",
            "top.delayed.body.v",
            "top.triggered.body.v",
        ]
    );
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(source),
    )];
    assert_eq!(
        iapyx::elab::probe::lines(files, Some("top")).unwrap(),
        ["top.left.body 32", "top.right.body 8"]
    );
}

#[test]
fn labeled_for_blocks_enclose_the_header_body_and_disable() {
    for header in ["int i = 0", "i = 0"] {
        let source = format!(
            r#"module top; int i;
            initial begin
                loop_label: for ({header}; i < 2; i++) begin : body
                    int v;
                    $display("%m %0d", $bits(v));
                    disable loop_label;
                end
                $display("%m after");
            end
        endmodule"#
        );
        let found = systemverilog(&source);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let design = &found.design;
        let top = procedural(&found, "top", 0).1;
        let label = stmt(&found, top).children()[0];
        assert!(
            matches!(&stmt(&found, label).kind, StmtKind::Block { name: Some(name), .. } if name == "loop_label")
        );
        let loop_stmt = stmt(&found, label).children()[0];
        let StmtKind::For { body, .. } = stmt(&found, loop_stmt).kind else {
            panic!("expected the labeled for loop")
        };
        let disable = stmt(&found, body).children()[1];
        assert!(
            matches!(stmt(&found, disable).kind, StmtKind::Disable { target: Some(id), .. } if id == label)
        );
        assert!(matches!(
            design.find("top.loop_label"),
            Some(Found::Scope(_))
        ));
        if header.starts_with("int") {
            object(&found, "top.loop_label.unnamedblk1.i");
        }
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&source),
        )];
        let lines = iapyx::elab::probe::lines(files, Some("top")).unwrap();
        assert_eq!(lines, ["top.loop_label.body 32", "top after"]);
        object(&found, "top.loop_label.body.v");
        assert!(design.find("top.body").is_none());
    }
}

#[test]
fn escaped_block_paths_find_the_same_scope_and_object_in_both_spellings() {
    let source = r#"module top;
        initial begin : \worker int v; $display("%m"); end
        initial begin int i; begin : \worker int v; $display("%m"); end end
    endmodule"#;
    let found = systemverilog(source);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let files = vec![SourceFile::new(
        "top.sv",
        Language::SystemVerilog.parse(source),
    )];
    let paths = iapyx::elab::probe::lines(files, Some("top")).unwrap();
    assert_eq!(paths, ["top.worker", "top.unnamedblk1.worker"]);
    for path in paths {
        let escaped = path.replace("worker", r"\worker ");
        let Some(Found::Scope(scope)) = found.design.find(&escaped) else {
            panic!("expected a scope at {escaped}")
        };
        assert_eq!(found.design.find(&path), Some(Found::Scope(scope)));
        let v = found.design.lookup(scope, "v").unwrap();
        for name in [path, escaped] {
            assert_eq!(
                found.design.find(&format!("{name}.v")),
                Some(Found::Object(v))
            );
        }
    }
}

#[test]
fn escaped_root_and_instance_names_match_without_changing_array_indices() {
    let found = systemverilog(
        r"module leaf; int v; endmodule
        module \top ; leaf \arr [1:0] (); leaf \arr[1] (); endmodule",
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let first = instance(&found, "top.arr[1]");
    assert_eq!(instance(&found, r"\top .\arr [1]"), first);
    assert_ne!(instance(&found, r"top.\arr[1] "), first);
    assert_eq!(
        object(&found, "top.arr[1].v"),
        object(&found, r"\top .\arr [1].\v ")
    );
}

#[test]
fn block_event_initializers_are_reported_at_the_expression() {
    let plain = systemverilog("module top; initial begin : b event src, e; -> e; end endmodule");
    assert!(plain.diagnostics.is_empty(), "{}", plain.render());
    assert_eq!(
        plain.design.object(object(&plain, "top.b.e")).kind,
        ObjKind::Event
    );
    for rhs in ["src", "missing", "null", r#""text""#] {
        let source =
            format!("module top; initial begin : b event src, e = {rhs}; -> e; end endmodule");
        let found = systemverilog(&source);
        let [error] = found.diagnostics.as_slice() else {
            panic!("{}", found.render())
        };
        assert_eq!(error.code, Code::Unsupported);
        assert!(
            error.message.contains("event declaration initializer"),
            "{}",
            found.render()
        );
        assert_eq!(
            error.loc.unwrap().start as usize,
            source.find("= ").unwrap() + 2
        );
        assert_eq!(found.design.sources().text(error.loc.unwrap()), Some(rhs));
        assert!(!found.design.is_complete());
    }
}

#[test]
fn block_display_arguments_resolve_at_their_reference_position() {
    for (before, after, path) in [("", "int P;", "top.P"), ("int P;", "", "top.g.P")] {
        let source = format!(
            r#"module top;
                parameter P = 12;
                if (1) begin : g
                    {before}
                    initial $display("%m %0d", P);
                    initial begin : b
                        int v;
                        $display("%m %0d", P);
                    end
                    {after}
                end
            endmodule"#
        );
        let found = systemverilog(&source);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        for (offset, _) in source.match_indices(", P)") {
            let reference = found
                .design
                .exprs()
                .iter()
                .find(|expr| expr.loc.start as usize == offset + 2)
                .unwrap();
            assert!(matches!(reference.kind, ExprKind::Ref(id) if id == object(&found, path)));
        }
        let files = vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&source),
        )];
        let lines = iapyx::elab::probe::lines(files, Some("top"));
        if before.is_empty() {
            assert_eq!(lines.unwrap(), ["top.g 12", "top.g.b 12"]);
        } else {
            assert!(lines
                .unwrap_err()
                .contains("`P` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums"));
        }
    }
}

#[test]
fn block_labels_share_the_module_and_generate_declaration_namespace() {
    for declaration in [
        "int x;",
        "wire x;",
        "event x;",
        "parameter x = 1;",
        "specparam x = 1;",
        "leaf x();",
        "leaf x[1:0]();",
        "if (1) begin : x end",
        "if (0) begin : x end",
        "genvar x;",
        r"int \x ;",
    ] {
        for (first, second) in [
            (declaration, "initial begin : x int v; end"),
            ("initial begin : x int v; end", declaration),
        ] {
            for (open, close) in [("", ""), ("if (1) begin : g", "end")] {
                if !open.is_empty() && declaration.starts_with("specparam") {
                    continue;
                }
                let source = format!("module leaf; endmodule\nmodule top; {open}\n  {first}\n  {second}\n{close} endmodule");
                let found = systemverilog(&source);
                let [duplicate] = found.diagnostics.as_slice() else {
                    panic!("{source}\n{}", found.render());
                };
                assert_eq!(duplicate.code, Code::Duplicate, "{source}");
                assert_eq!(
                    found.design.position(duplicate.loc.unwrap()).unwrap().line,
                    4,
                    "{source}"
                );
                assert_eq!(
                    found.design.position(duplicate.notes[0].loc).unwrap().line,
                    3,
                    "{source}"
                );
                assert!(found.has_errors());
            }
        }
    }
    for source in [
        "module top(input wire x); initial begin : x end endmodule",
        "module top(x); input x; initial begin : x end endmodule",
    ] {
        let found = systemverilog(source);
        let [duplicate] = found.diagnostics.as_slice() else {
            panic!("{source}\n{}", found.render());
        };
        assert_eq!(duplicate.code, Code::Duplicate);
        assert!(duplicate.notes[0].loc.start < duplicate.loc.unwrap().start);
    }
    let found = systemverilog("module top; int x; if (1) begin : g initial begin : x int v; end end initial begin : outer_b begin : x int v; end end endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(found.design.object(object(&found, "top.x")).name, "x");
    assert!(found.design.find("top.g.x.v").is_some());
    assert!(found.design.find("top.outer_b.x.v").is_some());
    let found =
        systemverilog("module top; initial begin : genblk1 end if (1) begin int x; end endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.find("top.genblk01.x").is_some());
}

#[test]
fn disable_binds_to_the_nearest_canonical_block_label() {
    for (outer, inner, target) in [("work", r"\work", "work"), (r"\work", "work", r"\work")] {
        let source = format!("module top; initial begin : {outer} begin : inner_b begin : {inner} int v; disable {target} ; end end end endmodule");
        let found = systemverilog(&source);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let outer = procedural(&found, "top", 0).1;
        let middle = stmt(&found, outer).children()[0];
        let inner = stmt(&found, middle).children()[0];
        let disable = stmt(&found, inner).children()[0];
        assert!(
            matches!(stmt(&found, disable).kind, StmtKind::Disable { target: Some(id), .. } if id == inner)
        );
    }
    let source = "module top; initial begin : work begin : inner_b int work; disable work; end end endmodule";
    let found = systemverilog(source);
    let [error] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert_eq!(error.code, Code::Undeclared);
    assert!(error.message.contains("does not name a block or a task"));
    assert_eq!(
        error.notes[0].loc.start as usize,
        source.find("int work").unwrap() + 4
    );
    let outer = procedural(&found, "top", 0).1;
    let inner = stmt(&found, outer).children()[0];
    assert!(matches!(
        stmt(&found, stmt(&found, inner).children()[0]).kind,
        StmtKind::Disable { target: None, .. }
    ));
}

#[test]
fn procedural_assignments_resolve_at_the_reference_position_with_or_without_a_block_label() {
    for label in ["", ": b"] {
        for (before, after, path) in [
            ("logic [3:0] x;", "", "top.g.x"),
            ("", "logic [3:0] x;", "top.x"),
        ] {
            let source = format!(
                "module top;
                    logic [15:0] x;
                    if (1) begin : g
                        {before}
                        initial begin {label} x = 1; end
                        {after}
                    end
                endmodule"
            );
            let found = systemverilog(&source);
            assert!(found.diagnostics.is_empty(), "{}", found.render());
            let mut ids = Vec::new();
            references(&found, procedural(&found, "top", 0).1, &mut ids);
            assert_eq!(ids, [object(&found, path)], "{source}");
        }
    }
}

#[test]
fn procedural_reads_of_a_later_module_variable_point_to_its_declaration() {
    for process in [
        "initial begin y = x; end",
        "initial begin : b y = x; end",
        "always @(posedge x) y = 1;",
    ] {
        let source = format!("module top; int y; {process} logic [7:0] x; endmodule");
        let found = systemverilog(&source);
        let [error] = found.diagnostics.as_slice() else {
            panic!("{source}\n{}", found.render());
        };
        assert_eq!(error.code, Code::Undeclared);
        assert_eq!(error.message, "`x` is used before its declaration");
        assert_eq!(error.loc.unwrap().start as usize, source.find('x').unwrap());
        assert_eq!(
            error.notes[0].loc.start as usize,
            source.rfind('x').unwrap()
        );
        assert_eq!(error.severity, Severity::Error);
    }
}

#[test]
fn procedural_ranges_resolve_names_at_the_reference_position() {
    for (before, after, width) in [("logic [3:0] x;", "", 4), ("", "logic [3:0] x;", 16)] {
        let source = format!(
            r#"module top;
            logic [15:0] x;
            function automatic int same(input int n); return n; endfunction
            if (1) begin : g
                {before}
                initial begin : b
                    logic [$bits(x)-1:0] y;
                    logic [same($bits(x))-1:0] z;
                    logic [1:0] array [$bits(x)];
                end
                {after}
            end
        endmodule"#
        );
        let found = systemverilog(&source);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        for name in ["y", "z"] {
            let ty = found
                .design
                .object(object(&found, &format!("top.g.b.{name}")))
                .ty;
            assert_eq!(found.design.r#type(ty).width(), Some(width));
        }
        let ty = found.design.object(object(&found, "top.g.b.array")).ty;
        assert_eq!(found.design.r#type(ty).elements(), Some(width));
    }
    let found = systemverilog(
        r#"module top;
        parameter x = 16;
        function automatic int same(input int n); return n; endfunction
        if (1) begin : g
            initial begin : b
                logic [x-1:0] y;
                logic [same(x)-1:0] z;
            end
            logic [3:0] x;
        end
    endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for name in ["y", "z"] {
        let ty = found
            .design
            .object(object(&found, &format!("top.g.b.{name}")))
            .ty;
        assert_eq!(found.design.r#type(ty).width(), Some(16));
    }
    let found = systemverilog("module top(q); output [7:0] q; initial begin : b logic [$bits(q)-1:0] y; end reg [7:0] q; endmodule");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let ty = found.design.object(object(&found, "top.b.y")).ty;
    assert_eq!(found.design.r#type(ty).width(), Some(8));
}

#[test]
fn a_block_variable_in_an_automatic_module_is_reported_before_static_initialization() {
    let found = systemverilog(
        r#"module automatic top;
        initial repeat (2) begin : b
            int n = 5;
            n = n + 1;
        end
    endmodule"#,
    );
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("{}", found.render());
    };
    assert_eq!(diagnostic.code, Code::Unsupported);
    assert_eq!(diagnostic.section, Some(Section::LocalDeclarations));
    assert!(diagnostic.message.contains("automatic module lifetime"));
    assert_eq!(
        found.design.position(diagnostic.loc.unwrap()).unwrap().line,
        3
    );
    assert!(!found.design.is_complete());
    let top = found.design.roots()[0];
    let processes: Vec<_> = found.design.processes_of(top).collect();
    assert_eq!(processes.len(), 1);
    assert_eq!(procedural(&found, "top", 0).0, Construct::Initial);
}

/// A parameter of a block that hides an enclosing one is in scope in the
/// whole block, so its own value or its own packed bounds naming it are a
/// recursive reference, reported at the source (IEEE 1800 §6.20.1) and not
/// read from the parameter it hides.
#[test]
fn a_parameter_of_a_block_naming_itself_is_a_recursive_reference() {
    for keyword in ["parameter", "localparam"] {
        let found = plain(&format!(
            "module top;\n  parameter N = 4;\n  initial begin : b\n    {keyword} N = N + 1;\n  end\nendmodule\n"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{keyword}: {}", found.render());
        assert!(errors[0].starts_with("top.v:4:"), "{errors:?}");
        assert!(errors[0].contains("`N`"), "{errors:?}");
    }
    let found = plain(concat!(
        "module top;\n  parameter W = 8;\n  initial begin : b\n",
        "    localparam [W-1:0] W = 3, B = 129;\n  end\nendmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("top.v:4:") && e.contains("`W`")),
        "{}",
        found.render()
    );
}

/// A call's arguments see the block parameter being declared. Its body
/// resolves free names in the module where the function was declared.
#[test]
fn block_parameter_self_reference_in_a_function_argument() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam N = 4;\n",
        "  function automatic int add_n(input int x); return N + x; endfunction\n",
        "  initial begin : good\n",
        "    localparam N = add_n(3);\n",
        "  end\n",
        "  initial begin : bad_value\n",
        "    localparam N = add_n(N);\n",
        "  end\n",
        "  initial begin : bad_bound\n",
        "    localparam [add_n(N)-1:0] N = 3;\n",
        "  end\nendmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:8:26: `N` is defined in terms of itself: a recursive parameter reference",
            "top.sv:11:23: `N` is defined in terms of itself: a recursive parameter reference",
        ],
        "{}",
        found.render()
    );
    assert_eq!(value_of(&found, "top.bad_value.N"), None);
    assert_eq!(
        value_of(&found, "top.good.N"),
        Some(Const::int(7, 32, true))
    );
}

#[test]
fn block_parameter_self_reference_in_a_width_query() {
    for (module, block) in [("logic [7:0] N;", ""), ("", "logic [7:0] N;")] {
        let found = systemverilog(&format!(
            "module top;\n  {module}\n  initial begin : outer\n    {block}\n    begin : inner\n      localparam N = $bits(N);\n    end\n  end\nendmodule\n"
        ));
        assert_eq!(
            problems(&found, Severity::Error),
            ["top.sv:6:28: `N` is defined in terms of itself: a recursive parameter reference"],
            "{}",
            found.render()
        );
        assert_eq!(value_of(&found, "top.outer.inner.N"), None);
    }
}

#[test]
fn block_parameter_self_reference_with_an_escaped_identifier() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  localparam N = 4;\n",
        "  initial begin : b\n",
        "    localparam N = \\N + 1;\n",
        "  end\nendmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        ["top.sv:4:20: `N` is defined in terms of itself: a recursive parameter reference"],
        "{}",
        found.render()
    );
    assert_eq!(value_of(&found, "top.b.N"), None);
}

/// The declarations every probe of the two constant evaluators stands in.
const EVALUATOR_PROBE_DECLARATIONS: &str = "parameter P = 8; localparam [7:0] V = 8'hA5; \
 localparam real R = 2.5; localparam string S = \"abc\"; localparam int A[4] = '{1, 2, 3, 4}; \
 parameter type T = logic [3:0]; wire [7:0] w; logic [4:0] v; localparam bit [3:0] B = 4'b1010; \
 localparam X = 4'bx010; localparam signed [7:0] N = -8'sd3; \
 localparam real NAN = $sqrt(-1.0); localparam real INF = 1e308 * 10.0;";

/// The constant functions a probe may call, declared in the module only
/// when the probe calls them: a function no constant expression calls is
/// reported where it is declared.
const EVALUATOR_PROBE_FUNCTIONS: &[(&str, &str)] = &[
    (
        "f",
        "function automatic integer f(input integer n); f = n * 2; endfunction",
    ),
    (
        "fact",
        "function automatic integer fact(input integer n); if (n <= 1) return 1; return n * \
         fact(n - 1); endfunction",
    ),
    (
        "rfun",
        "function automatic real rfun(input real x); return x / 2; endfunction",
    ),
    (
        "bits",
        "function automatic logic [3:0] bits(input logic [3:0] x); return ~x; endfunction",
    ),
    (
        "byteat",
        "function automatic byte byteat(input string s, input integer i); return s[i]; \
         endfunction",
    ),
    (
        "names_in",
        "function automatic integer names_in(input integer k); return P * k + N + B + (S.len() << 8); \
         endfunction",
    ),
    (
        "swap",
        "function automatic int swap(input logic [7:0] x); return {x[3:0], x[7:4]}; endfunction",
    ),
    (
        "codes",
        "function automatic int codes(input string s); string t; t = {s, \"d\"}; return t.len() * \
         10 + t.getc(2); endfunction",
    ),
];

/// The strings the probes of an index of a string stand in: one of two
/// characters, and names for an index with a bit at or above the 32nd.
const STRING_INDEX_DECLARATIONS: &str = "localparam string S = \"ab\"; \
 localparam longint L = 64'h1_0000_0001; localparam longint unsigned U = 64'h1_0000_0000;";

/// An index of a string parameter and the byte it reads. IEEE 1800-2017
/// Table 6-9 (§6.16) makes `S[i]` semantically equivalent to `S.getc(i)`,
/// and §6.16.3 gives `getc` an `int` for its index, so an index is cut to
/// 32 signed bits before it is read: a bit at or above the 32nd is dropped,
/// known or not, a bit that is not known among the 32 kept reads 0, and an
/// index outside the string reads 0. An unbased literal is as wide as that
/// `int`, and `+`, `-`, `~` and the parentheses pass that width to it
/// (§5.7.1; Table 5-22). Every byte of `"ab"` is below 0x80, so the sign of
/// the byte is read by `STRING_BYTES` instead. Verilator prints the byte of
/// each row for `localparam A = S[...]` as iapyx reads it, except the rows
/// with an unbased literal under `~`, `-` or parentheses, which it applies
/// at one bit: it prints 98 for `~('0)`, `~'0`, `-(-'1)` and `~(~'1)` and 97
/// for `~-'1`, as `tests/typing_differential.rs::an_index_of_a_string_matches_verilator`
/// records for the pinned 5.054.
const STRING_INDEXES: &[(&str, i128)] = &[
    ("0", 97),
    ("1", 98),
    ("2", 0),
    ("-1", 0),
    ("1'bx", 0),
    // A bit at or above the 32nd is dropped, known or not.
    ("64'h1_0000_0001", 98),
    ("64'h1_0000_0000", 97),
    ("64'h1_0000_0002", 0),
    ("64'hffff_ffff", 0),
    ("64'h1_ffff_ffff", 0),
    ("64'shffff_fffe", 0),
    ("64'hxxxx_xxxx_0000_0001", 98),
    ("64'h0000_0001_xxxx_xxxx", 0),
    ("(129'h1 << 128) | 129'h1", 98),
    ("L", 98),
    ("U", 97),
    // An unbased literal is as wide as the `int`.
    ("'1", 0),
    ("'0", 97),
    ("('1)", 0),
    ("+'1", 0),
    ("-'1", 98),
    ("~'1", 97),
    // Parentheses and `~` and `-` pass that width to the literal
    // (Table 5-22), so each of these is a negative `int`.
    ("~('0)", 0),
    ("~'0", 0),
    ("-(-'1)", 0),
    ("~(~'1)", 0),
    ("~-'1", 0),
];

/// An index of a string that is self-determined (IEEE 1800-2017 §11.6.1),
/// with the byte it reads, as a parameter alone: each expression has
/// another value as the argument of a call, which is read in the width of
/// the formal. So `S[8'hff + 8'd2]` is 98, the sum of 8-bit operands.
const STRING_INDEXES_ALONE: &[(&str, i128)] = &[
    ("1 ? '1 : '1", 98),
    ("8'hff + 8'd2", 98),
    ("8'd128 << 1", 97),
    ("32'hffff_fffe", 0),
];

/// The strings the probes of the byte of a string stand in: `H` ends in
/// 0xff, `A` in 0x80 and 0xfe, `S` is text and `E` is empty.
const STRING_BYTES_DECLARATIONS: &str = "localparam string H = 24'h6162ff; \
 localparam string A = 24'h6180fe; localparam string S = \"ab\"; localparam string E = \"\";";

/// A byte at or above 0x80 read from a string by its index, as a parameter
/// takes it: the declaration without its value, the initializer, the bits
/// and whether the parameter is signed. IEEE 1800-2017 Table 6-9 (§6.16)
/// makes `S[i]` semantically equivalent to `S.getc(i)`, §6.16.3 gives
/// `getc` the type `byte`, and §6.11.1 makes `byte` a signed 8-bit integer:
/// a byte at or above 0x80 reads negative, and a wider type takes it
/// extended with its sign bit (§6.11.2). An index outside the string or one
/// that is not known reads 0. Verilator 5.054 reads the byte unsigned, which
/// `tests/typing_differential.rs::an_index_of_a_string_matches_verilator`
/// records.
const STRING_BYTES: &[(&str, &str, &str, bool)] = &[
    ("localparam", "H[2]", "11111111", true),
    ("localparam", "A[1]", "10000000", true),
    ("localparam", "A[2]", "11111110", true),
    ("localparam", "S[1]", "01100010", true),
    ("localparam", "H[3]", "00000000", true),
    ("localparam", "H[-1]", "00000000", true),
    ("localparam", "E[0]", "00000000", true),
    ("localparam", "H[1'bx]", "00000000", true),
    (
        "localparam int",
        "H[2]",
        "11111111111111111111111111111111",
        true,
    ),
    ("localparam [11:0]", "H[2]", "111111111111", false),
    ("localparam [11:0]", "A[1]", "111110000000", false),
    ("localparam", "H[2] < 0", "1", false),
];

/// A value elaboration holds as the typing layer holds it.
fn typed_constant(constant: &Const) -> iapyx::typing::Value {
    use iapyx::typing::{Sign, Value};
    match constant {
        Const::Int { value, signed } => Value::Int(
            value.clone(),
            if *signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            },
        ),
        Const::Real(real) => Value::Real(*real),
        Const::Str(bytes) => Value::Str(bytes.clone()),
        other => panic!("a value the typing layer holds: {other:?}"),
    }
}

/// The value a constant function gives of the same expression as the
/// parameter holds: the function returns `logic [63:0]` for an integral
/// value, which the value fills by its own signedness (IEEE 1800 §11.8.2),
/// and a `real` for a real; elaboration reads no function that returns a
/// string, so `None` for one.
fn through_a_constant_function(
    declarations: &str,
    expression: &str,
    value: &iapyx::typing::Value,
) -> Option<iapyx::typing::Value> {
    let return_type = match value {
        iapyx::typing::Value::Real(_) => "real",
        iapyx::typing::Value::Str(_) => return None,
        _ => "logic [63:0]",
    };
    let declarations = format!("{declarations}{}", called_functions(expression));
    let found = systemverilog(&format!(
        "module top;\n  {declarations}\n  function automatic {return_type} probe_function();\n    \
         return {expression};\n  endfunction\n  localparam VIA_FUNCTION = probe_function();\nendmodule\n"
    ));
    assert!(
        problems(&found, Severity::Error).is_empty(),
        "`{expression}` in a constant function: {}",
        found.render()
    );
    top_parameter(&found, "VIA_FUNCTION")
        .as_ref()
        .map(typed_constant)
}

/// The functions of [`EVALUATOR_PROBE_FUNCTIONS`] that `expression` calls,
/// as the declarations of the module.
fn called_functions(expression: &str) -> String {
    EVALUATOR_PROBE_FUNCTIONS
        .iter()
        .filter(|(name, _)| {
            expression
                .match_indices(&format!("{name}("))
                .any(|(at, _)| {
                    !expression[..at].chars().next_back().is_some_and(|last| {
                        last == '$' || last == '_' || last.is_ascii_alphanumeric()
                    })
                })
        })
        .map(|(_, declared)| *declared)
        .collect()
}

/// Reads `expression` as the initializer of `PROBE`, declared `declared`,
/// in a module whose other declarations are `declarations`, and holds the
/// two evaluators to one value: the parameter elaboration holds against the
/// typing layer's parameter of the same declarations. Gives that value and
/// the scope of the declarations, for the expression to be read again.
fn one_parameter(
    family: &str,
    declarations: &str,
    declared: &str,
    expression: &str,
) -> (iapyx::typing::Value, iapyx::typing::MapScope) {
    use iapyx::typing::Binding;

    let declarations = format!("{declarations}{}", called_functions(expression));
    let declaration = format!("{declared} PROBE = {expression};");
    let found = systemverilog(&format!(
        "module top;\n  {declarations}\n  {declaration}\nendmodule\n"
    ));
    assert!(
        problems(&found, Severity::Error).is_empty(),
        "{family}: `{expression}`: {}",
        found.render()
    );
    let elaborated = top_parameter(&found, "PROBE")
        .unwrap_or_else(|| panic!("{family}: `{expression}` has no value"));

    let scope = typing::scope_of_sv(&format!("{declarations}\n{declaration}"));
    let Binding::Value {
        value: Some(typed), ..
    } = scope
        .get("PROBE")
        .unwrap_or_else(|| panic!("{family}: `{expression}` names nothing"))
    else {
        panic!("{family}: `{expression}` has no value in the typing layer");
    };
    assert_eq!(
        typed_constant(&elaborated),
        *typed,
        "{family}: `{expression}` as a parameter"
    );
    (typed.clone(), scope)
}

/// Reads `expression` on its own over `scope`, not as a parameter, and
/// holds it to `value`.
fn read_on_its_own(
    family: &str,
    scope: &iapyx::typing::MapScope,
    expression: &str,
    value: &iapyx::typing::Value,
) {
    use iapyx::typing::{Diagnostics, Evaluator};

    let node = typing::expr_sv(expression);
    let mut diagnostics = Diagnostics::new();
    let on_its_own = Evaluator::new(scope, &mut diagnostics).evaluate(&node, None);
    assert!(
        !diagnostics.has_errors(),
        "{family}: `{expression}`: {:?}",
        diagnostics.messages()
    );
    assert_eq!(
        on_its_own.as_ref(),
        Some(value),
        "{family}: `{expression}` read on its own"
    );
}

/// The same `expression`, returned by a constant function, gives the value
/// the parameter does (IEEE 1800-2017 §13.4.3): the typing layer's evaluator
/// reads the expression over the elaboration scope for the parameter and
/// runs the function with it, and the typing layer's own scope reads both
/// the same. The function returns the value in as many bits as the
/// parameter's value has, so that an operator's operands keep the width they
/// have on their own (IEEE 1800-2017 §11.8.2), and a real as it is.
fn a_constant_function_gives_the_parameter_s_value(
    family: &str,
    declarations: &str,
    expression: &str,
    parameter: &iapyx::typing::Value,
) {
    use iapyx::typing::{Binding, Value};

    let (returns, extended) = match parameter {
        Value::Int(value, _) => (
            format!("[{}:0]", value.width() - 1),
            Const::Int {
                value: value.clone(),
                signed: false,
            },
        ),
        Value::Real(real) => ("real".to_owned(), Const::Real(*real)),
        _ => panic!("{family}: `{expression}` is neither an integral nor a real value"),
    };
    let body = format!(
        "{declarations}{}\nfunction automatic {returns} pick(); pick = {expression}; endfunction\n\
         localparam PROBE = {expression};\nlocalparam VIA = pick();",
        called_functions(expression)
    );
    let found = systemverilog(&format!("module top;\n  {body}\nendmodule\n"));
    assert!(
        problems(&found, Severity::Error).is_empty(),
        "{family}: `{expression}` in a constant function: {}",
        found.render()
    );
    let via = top_parameter(&found, "VIA").unwrap_or_else(|| {
        panic!("{family}: `{expression}` gave no value through a constant function")
    });
    assert_eq!(
        via, extended,
        "{family}: `{expression}` through a constant function"
    );
    let scope = typing::scope_of_sv(&body);
    let Binding::Value {
        value: Some(typed), ..
    } = scope
        .get("VIA")
        .unwrap_or_else(|| panic!("{family}: `pick()` names nothing in the typing layer"))
    else {
        panic!("{family}: `pick()` has no value in the typing layer");
    };
    assert_eq!(
        typed_constant(&via),
        *typed,
        "{family}: `pick()` as a parameter"
    );
}

/// The two constant evaluators give one value in every construct family
/// where they agree (#511): elaboration, reading a `localparam`, and the
/// typing layer, reading the same declaration into a scope. The names are
/// read through the typing layer's evaluator (#514, IEEE 1800-2017
/// §6.20.2), where a parameter gives its value and where a constant function
/// reads one: the function's body runs with the parameters of the instance,
/// and its call gives the value the typing layer gives the same call. A
/// concatenation, a replication and the select after them (#519) are read
/// the same way, as are selects of a named constant (#515), casts and signedness functions (#520), bit-vector
/// queries (#522), string methods (#525), and `$bits`, `$clog2` and the
/// array query functions (#523), which read a net, a variable, an array, a
/// string and a type parameter with a packed dimension by their types. An
/// `inside` expression and a streaming concatenation (#526) are read by the
/// typing evaluator alone, by `==` against each candidate and by the bits
/// the slice size names (IEEE 1800-2017 §11.4.13, §11.4.14), and `$bits` of
/// `type(...)` counts the type (§6.23, §20.6). A call of a constant
/// function goes to that evaluator whole as well (#521, IEEE 1800-2017
/// §13.4): a bare call gives one value as a parameter initializer and
/// inside a constant function. Each migrated family is held
/// to one value in a parameter and a constant function.
///
/// The same holds for number, string and unbased literals (#513):
/// `number_string_and_unbased_literals_give_one_value_in_each_place_a_constant_expression_is_read`
/// reads them in a parameter, in a constant function, in a range bound, in
/// a condition and in a probe. The families where the evaluators differ,
/// with the clause each difference turns on, are the table of
/// `docs/constant-evaluators.md`.
///
/// The index of a string is a family elaboration no longer reads itself
/// (#516): it has the typing layer's evaluator read `S[i]` over the scope
/// of the plan. So each row of `STRING_INDEXES` is read two ways, as the
/// parameter `S[i]` and inside the constant function `byteat`, which the
/// typing layer runs, and both read the byte the standard gives. In the
/// function the index is the `integer` argument `i`: a bit at or above the
/// 32nd is dropped where the argument is converted, and an unbased literal
/// is as wide as that `integer`, as it is at the index itself, so every row
/// reads alike both ways. The rows of `STRING_INDEXES_ALONE` are read as
/// the parameter alone.
#[test]
fn elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family() {
    use iapyx::typing::{Binding, Sign, Value};

    let probes: &[(&str, &[&str])] = &[
        ("names", &["P", "N", "B", "S"]),
        (
            "names in a constant function",
            &["names_in(2)", "names_in(P)"],
        ),
        (
            "selects",
            &[
                "V[2+:4]",
                "V[P-:4]",
                "V[15-:8]",
                "V[0+:8]",
                "V[2'bx+:2]",
                "V[1'bz-:4]",
                "V[3:1]",
                "V[3:1][1]",
                "V[15:12]",
                "V[15:8]",
                "V[-1]",
                "V[1'bx]",
                "V[X]",
                "B[9]",
                "B[9:6]",
                "B[3:-2]",
                "B[2'bx]",
                "B[P+1]",
                "N[40]",
                "N[3:1]",
                "X[3:0]",
                "X[P+1]",
                "A[P/2]",
                "A[1][5]",
                "A[1][1:0]",
                "A[1][31]",
            ],
        ),
        ("string index", &["S[1]", "S['1]", "S[-1]", "S[X]"]),
        (
            "unary operators",
            &[
                "-P", "^X", "~-N", "&B", "!X", "!B", "+V", "|V", "~&X", "~|X", "~^X", "^~B", "-N",
                "!V", "~-V",
            ],
        ),
        (
            "binary operators",
            &[
                "V << 2",
                "N >>> 2",
                "X ** 2",
                "8'sd100 + 8'sd100",
                "V == R",
                "-7 % 2",
                "X <-> X",
                "P % 0",
                "2 ** 128",
                "V >> 1",
                "N >> 1",
                "8'sd100 << 1",
                "8'sd100 <<< 1",
                "8'sd100 >>> 1",
                "V * 2",
                "V / 3",
                "V & N",
                "V | N",
                "V ^ N",
                "V ~^ N",
                "V == N",
                "V != N",
                "V === 8'ha5",
                "V !== 8'ha5",
                "V <= N",
                "V > N",
                "V < N",
                "V >= N",
                "V && P",
                "V || P",
                "P -> V",
                "P <-> V",
                // Two strings or a string and a string literal compare in
                // lexicographic order (IEEE 1800-2017 §6.16, Table 6-9), and
                // a prefix is less. Icarus Verilog 13.0 compares the
                // characters as vectors; the standard decides.
                "S < \"b\"",
                "S < \"abd\"",
                "S < \"ab\"",
                "\"ab\" < S",
                "\"b\" < S",
                "S.len() + P",
                "f(P) + N",
                "rfun(1.0) + R",
                "R * R",
                "R / R",
                "R - 2.5",
                "R < 3.0",
                "R == 2.5",
                "R != 2.5",
                "R >= 2.5",
                "R <= 2.5",
                "R > 2.5",
                "R == 2.5 && 1",
            ],
        ),
        (
            "conditional expressions",
            &[
                "X ? 8'h0F : 8'hF0",
                "1 ? 1 : 1 / 0",
                "P ? V : 8'h0F",
                "P ? \"a\" : \"bcd\"",
                "X ? 1 : 2 / 0",
                "P ? S : 66",
                "P ? 66 : S",
                "(P ? (V + V + V) : 8'd0) + 16'd0",
            ],
        ),
        (
            "concatenation and replication",
            &[
                "{V, 8'h0F}[7:2]",
                "{2{V}}[31:24]",
                "{B, B}",
                "{X[9], B[9]}",
                "{B[9] & B[9], 1'b1}",
                // The state type of the vector: two-state operands read `0`
                // outside it and a literal operand reads `x` (IEEE 1800-2017
                // §11.4.12, §11.5.1).
                "{B, B}[8]",
                "{8'h5A, 8'hA5}[9+:8]",
                // A replication with a count of zero is ignored beside an
                // operand of a positive size (§11.4.12.1).
                "{ {0{V}}, B }",
                "{3{ {0{B}}, B }}",
                // A string operand makes the whole a string (§6.16).
                "{S}",
                "{S, \"cd\"}",
                "{2{S}}",
                "{S}[0]",
                "{S, 8'hFF}[2]",
                // The family inside a constant function, which runs in the
                // typing layer's evaluator for each parameter it initializes.
                "swap(8'hA5)",
                "codes(S)",
            ],
        ),
        (
            "casts",
            &[
                "8'(P)",
                "int'(8'hFF)",
                "bit'(X)",
                "signed'(4'(V))",
                "real'(\"A\")",
                "string'(300)",
                "T'(0)",
                "byte'(8'hFF)",
                "(4)'(1)",
                "(P)'(1)",
                "(P+1)'(1)",
                "(2+2)'(1)",
                "V'(0)",
                "P'(0)",
                "bit'(\"a\")",
                "int'(\"a\")",
                "longint'(\"a\")",
                "unsigned'(\"a\")",
                "int'(S)",
                "realtime'(P)",
                "shortreal'(P)",
                "const'(P)",
                "real'(8'hx1)",
                "real'(X)",
                "real'(S)",
            ],
        ),
        (
            "$signed and $unsigned",
            &[
                "$signed(4'(V))",
                "$unsigned(N)",
                "$signed(\"A\")",
                "$signed(B)",
                "$unsigned(B)",
            ],
        ),
        (
            "$bits and $clog2",
            &[
                "$clog2(1e40)",
                "$clog2(4294967296)",
                "$bits(logic [7:0] [0:3])",
                "$bits(w[3:0])",
                "$bits(f(1))",
                "$bits($signed(V))",
                "$bits(w)",
                "$bits(v)",
                "$bits(A)",
                "$bits(S)",
                "$bits(T [1:0])",
            ],
        ),
        (
            "constant functions",
            &[
                "f(3)",
                "fact(5)",
                "bits(4'h0)",
                "rfun(1.0)",
                "f(X)",
                "{f(1), f(2)}",
                "(f(3))",
                "byteat(\"abc\", 1)",
                "f(.n(3))",
            ],
        ),
        (
            "array query functions",
            &[
                "$left(V, 1)",
                "$unpacked_dimensions(logic [7:0] [0:3])",
                "$size(A[1])",
                "$size(T)",
                "$size(12'(V))",
                "$size(w)",
                "$size(v)",
                "$left(w)",
                "$size(w [1:0])",
                "$size(v[0])",
                "$size(T [1:0])",
                "$left(T [1:0])",
                "$size(S)",
                "$left(S)",
                "$dimensions(S)",
            ],
        ),
        (
            "parentheses, min:typ:max and attributes",
            &["(1:2:3)", "1 + (* attr *) 2", "((V))", "(P ? 1 : 2) + 0"],
        ),
        (
            "`inside` and streaming concatenation",
            &[
                "P inside {1, 2}",
                "8 inside {1, [7:9]}",
                "1'b1 inside {1'b1}",
                "V inside {8'hA5, 8'h5A}",
                "{>>{V}}",
                "{<<4{V}}",
                "{<<{V}}",
                "$bits(type(T))",
            ],
        ),
    ];
    for (family, expressions) in probes {
        for expression in *expressions {
            let (value, scope) = one_parameter(
                family,
                EVALUATOR_PROBE_DECLARATIONS,
                "localparam",
                expression,
            );
            read_on_its_own(family, &scope, expression, &value);

            // The same expression in a constant function gives the value
            // the parameter holds.
            if matches!(*family, "casts" | "$signed and $unsigned") {
                let expected = match &value {
                    Value::Int(bits, sign) => {
                        Some(Value::Int(bits.resized(64, *sign), Sign::Unsigned))
                    }
                    Value::Real(real) => Some(Value::Real(*real)),
                    _ => None,
                };
                assert_eq!(
                    through_a_constant_function(EVALUATOR_PROBE_DECLARATIONS, expression, &value),
                    expected,
                    "{family}: `{expression}` in a constant function"
                );
            }
            // A function's body does not call another one here.
            let nested_call = expression.contains("f(1)");
            if matches!(*family, "unary operators" | "binary operators")
                || (!nested_call
                    && matches!(
                        *family,
                        "selects"
                            | "$bits and $clog2"
                            | "array query functions"
                            | "constant functions"
                            | "`inside` and streaming concatenation"
                    ))
            {
                a_constant_function_gives_the_parameter_s_value(
                    family,
                    EVALUATOR_PROBE_DECLARATIONS,
                    expression,
                    &value,
                );
            }
        }
    }

    // A unary and a binary operator are the typing evaluator's reading
    // wherever elaboration reads a constant (#517), with the operands and
    // the width the context gives them. Each row the measurement of #511
    // found the two evaluators reading differently gives the standard's
    // value, in a parameter initializer and in a constant function alike:
    // `!` of a real is 0 and of a zero real 1, a NaN and an infinity
    // included (IEEE 1364-2005 Table 5-22; IEEE 1800-2017 §11.4.9, Table
    // 11-21); a string literal is the packed constant of its characters
    // (§5.9); and `!` of a nonempty string parameter is 0 (§11.4.9, Table
    // 11-21). The rows #524, #553 and #513 settled stay: an integral operand
    // with an unknown bit reads as a real by its known bits (IEEE 1364-2005
    // §4.8.2), a NaN compares as IEEE 754 reads it, and an unsized decimal
    // is 32 signed bits (IEEE 1364-2005 Table 5-22).
    for (expression, expected) in operator_rows() {
        let (value, _) = one_parameter(
            "operators",
            EVALUATOR_PROBE_DECLARATIONS,
            "localparam",
            expression,
        );
        assert_eq!(value, expected, "`{expression}` as a parameter");
        a_constant_function_gives_the_parameter_s_value(
            "operators",
            EVALUATOR_PROBE_DECLARATIONS,
            expression,
            &expected,
        );
    }

    // The width and the signedness of the parameter's declaration are the
    // context of the operator's operands: the operands are taken to that
    // width before the operator runs, and an unbased literal fills it (IEEE
    // 1800-2017 §11.8.2, §11.6.2, Table 11-21; §5.7.1). Elaboration reads the
    // initializer in that width through the typing evaluator, and the typing
    // layer converts its own value to the declaration.
    for (declared, expression, expected) in [
        ("localparam [15:0]", "V + V", Const::int(0x14a, 16, false)),
        (
            "localparam [8:0]",
            "8'd255 + 8'd1",
            Const::int(256, 9, false),
        ),
        ("localparam [15:0]", "N + N", Const::int(0xfffa, 16, false)),
        (
            "localparam signed [15:0]",
            "N + N",
            Const::int(0xfffa, 16, true),
        ),
        ("localparam [15:0]", "~V", Const::int(0xff5a, 16, false)),
        ("localparam [15:0]", "V - '1", Const::int(0xa6, 16, false)),
        ("localparam [15:0]", "'1 + V", Const::int(0xa4, 16, false)),
        ("localparam [15:0]", "V << 8", Const::int(0xa500, 16, false)),
        // Signed operands extend by their sign: `8'sh9c` is -100.
        (
            "localparam [15:0]",
            "8'sh9c + 8'sh9c",
            Const::int(0xff38, 16, false),
        ),
        (
            "localparam [15:0]",
            "8'sd100 + 8'sd100",
            Const::int(0xc8, 16, false),
        ),
        ("localparam [3:0]", "V + V", Const::int(0xa, 4, false)),
        (
            "localparam [15:0]",
            "P ? V : 8'h0f",
            Const::int(0xa5, 16, false),
        ),
    ] {
        let (value, _) = one_parameter(
            "context",
            EVALUATOR_PROBE_DECLARATIONS,
            declared,
            expression,
        );
        assert_eq!(
            typed_constant(&expected),
            value,
            "`{declared} PROBE = {expression}`"
        );
    }

    // A parameter with no written type takes the state of its type from the
    // operator (IEEE 1800-2017 §6.11.2, §6.20.2): two-state when the
    // operands give a two-state type to the operator, as a known number
    // literal does inside one and not as the operand of a signing cast,
    // which reads the state a concatenation would (§5.7, §11.4.12, §11.3.4),
    // and four-state for an operand of a four-state type. Both layers give
    // the parameter the same element.
    for (expression, bit) in [
        ("B + B", true),
        ("B & B", true),
        ("~B", true),
        ("&B", true),
        ("B == 8'd0", true),
        ("B + 8'd0", false),
        ("$signed(B + 8'd0)", false),
        ("{B + 8'd0, B}", true),
        ("V + 8'd0", false),
        ("B + V", false),
        ("B / 0", false),
        ("B + B[1]", true),
    ] {
        let (value, scope) = one_parameter(
            "state",
            EVALUATOR_PROBE_DECLARATIONS,
            "localparam",
            expression,
        );
        let Value::Int(bits, _) = &value else {
            panic!("`{expression}` is not an integral value")
        };
        assert_eq!(
            bits.is_two_state(),
            !expression.contains("/ 0"),
            "`{expression}`"
        );
        let Binding::Value { ty, .. } = scope.get("PROBE").unwrap() else {
            panic!("`{expression}` names nothing in the typing layer")
        };
        assert_eq!(ty.is_two_state(), bit, "`{expression}` in the typing layer");
        let found = systemverilog(&format!(
            "module top;\n  {EVALUATOR_PROBE_DECLARATIONS}  localparam PROBE = {expression};\nendmodule\n"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "`{expression}`: {}",
            found.render()
        );
        let probe = found.design.object(object(&found, "top.PROBE"));
        let element = found.design.r#type(probe.ty).element;
        assert_eq!(
            !element.is_four_state(),
            bit,
            "`{expression}` elaborated: {element:?}"
        );
    }

    for (index, byte) in STRING_INDEXES {
        // The parameter, which elaboration reads through the typing layer,
        // and the call, which the typing layer runs.
        for expression in [format!("S[{index}]"), format!("byteat(S, {index})")] {
            let (value, scope) = one_parameter(
                "string index",
                STRING_INDEX_DECLARATIONS,
                "localparam",
                &expression,
            );
            assert_eq!(value.to_i128(), Some(*byte), "string index: `{expression}`");
            read_on_its_own("string index", &scope, &expression, &value);
        }
    }
    for (index, byte) in STRING_INDEXES_ALONE {
        let expression = format!("S[{index}]");
        let (value, scope) = one_parameter(
            "string index",
            STRING_INDEX_DECLARATIONS,
            "localparam",
            &expression,
        );
        assert_eq!(value.to_i128(), Some(*byte), "string index: `{expression}`");
        read_on_its_own("string index", &scope, &expression, &value);
    }

    for (declared, initializer, bits, signed) in STRING_BYTES {
        let (value, _) = one_parameter(
            "the byte of a string",
            STRING_BYTES_DECLARATIONS,
            declared,
            initializer,
        );
        let Value::Int(read, sign) = &value else {
            panic!("`{initializer}` reads {value:?}, not as an integer");
        };
        assert_eq!(
            read.to_string(),
            *bits,
            "`{declared} PROBE = {initializer}`"
        );
        assert_eq!(
            *sign,
            if *signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            },
            "`{declared} PROBE = {initializer}`"
        );
    }
    // The same bytes inside the constant function.
    for (string, index, initializer) in [("H", "2", "H[2]"), ("A", "1", "A[1]"), ("A", "2", "A[2]")]
    {
        let (in_function, _) = one_parameter(
            "the byte of a string",
            STRING_BYTES_DECLARATIONS,
            "localparam",
            &format!("byteat({string}, {index})"),
        );
        let (as_parameter, _) = one_parameter(
            "the byte of a string",
            STRING_BYTES_DECLARATIONS,
            "localparam",
            initializer,
        );
        assert_eq!(
            in_function, as_parameter,
            "`byteat({string}, {index})` and `{initializer}`"
        );
    }
    // A `localparam` with no written type takes the type of the byte.
    let found = systemverilog(&format!(
        "module top;\n  {STRING_BYTES_DECLARATIONS}\n  localparam BYTE = H[2];\nendmodule\n"
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let byte = found.design.object(object(&found, "top.BYTE"));
    assert_eq!(found.design.r#type(byte.ty).width(), Some(8));
    assert!(found.design.r#type(byte.ty).signed);

    // The bit-vector queries and `$countbits` (IEEE 1800-2017 §20.9) are
    // read by the typing layer's evaluator (#522). A parameter initializer
    // and a constant function give one value, in elaboration and in the
    // typing layer alike, at the width and signedness of the result: an
    // `int` for a count, a `logic` bit for a flag (§20.9).
    for (expression, returns, expected) in [
        ("$countones(V)", "int", Const::int(4, 32, true)),
        ("$countones(X)", "int", Const::int(1, 32, true)),
        ("$countones(B)", "int", Const::int(2, 32, true)),
        ("$countones(\"A\")", "int", Const::int(2, 32, true)),
        (
            "$countones({1'b1, 125'b0, 4'bxz01})",
            "int",
            Const::int(2, 32, true),
        ),
        ("$onehot(V)", "logic", Const::int(0, 1, false)),
        ("$onehot(X)", "logic", Const::int(1, 1, false)),
        ("$onehot(4'b0xxz)", "logic", Const::int(0, 1, false)),
        ("$onehot0(4'b0xxz)", "logic", Const::int(1, 1, false)),
        ("$isunknown(X)", "logic", Const::int(1, 1, false)),
        ("$isunknown(B)", "logic", Const::int(0, 1, false)),
        ("$isunknown(f(1))", "logic", Const::int(0, 1, false)),
        ("$countbits(X, 'x, 'z)", "int", Const::int(1, 32, true)),
        (
            "$countbits(V, '0, '1, 'x, 'z)",
            "int",
            Const::int(8, 32, true),
        ),
        ("$countbits(V, P - 7, 'x)", "int", Const::int(4, 32, true)),
        ("$countbits(\"A\", '1, '0)", "int", Const::int(8, 32, true)),
        ("$countbits(4'bzzzz, 'z)", "int", Const::int(4, 32, true)),
        // A fixed-size unpacked array of bit-stream types is one bit-stream
        // (§6.24.3): the 128 bits of `{1, 2, 3, 4}`.
        ("$countones(A)", "int", Const::int(5, 32, true)),
        ("$onehot(A)", "logic", Const::int(0, 1, false)),
        ("$onehot0(A)", "logic", Const::int(0, 1, false)),
        ("$isunknown(A)", "logic", Const::int(0, 1, false)),
        ("$countbits(A, '0)", "int", Const::int(123, 32, true)),
    ] {
        let declarations = format!(
            "{EVALUATOR_PROBE_DECLARATIONS}{}",
            called_functions(expression)
        );
        for (body, place) in [
            (
                format!("localparam PROBE = {expression};"),
                "in a parameter",
            ),
            (
                format!(
                    "function automatic {returns} probe(); return {expression}; endfunction\n  \
                     localparam PROBE = probe();"
                ),
                "in a constant function",
            ),
        ] {
            let found = systemverilog(&format!(
                "module top;\n  {declarations}\n  {body}\nendmodule\n"
            ));
            let reported = problems(&found, Severity::Error);
            assert!(reported.is_empty(), "`{expression}` {place}: {reported:?}");
            assert_eq!(
                top_parameter(&found, "PROBE"),
                Some(expected.clone()),
                "`{expression}` {place}, elaborated"
            );

            let scope = typing::scope_of_sv(&format!("{declarations}\n{body}\n"));
            let Binding::Value {
                value: Some(typed), ..
            } = scope.get("PROBE").unwrap_or_else(|| {
                panic!("`{expression}` {place} names nothing in the typing layer")
            })
            else {
                panic!("`{expression}` {place} has no value in the typing layer");
            };
            assert_eq!(
                typed_constant(&expected),
                *typed,
                "`{expression}` {place}, typed"
            );
        }
    }
}

/// Short-circuiting skips evaluation, but the operands of an operator in
/// a constant expression must still be legal constant expressions. A type
/// query may name a variable (IEEE 1800-2017 §11.2.1, §11.4.7, §20.6.2).
#[test]
fn short_circuited_logical_operators_check_constant_reads() {
    for (operator, left, expected) in [("&&", 0, 0), ("||", 1, 1), ("->", 0, 1)] {
        for (declaration, rhs) in [
            ("logic signal;", "signal"),
            ("logic signal;", "(1 ? signal : 0)"),
            ("logic signal;", "(signal ? 1 : 0)"),
            ("logic [7:0] signal;", "($bits(signal) ? signal : 0)"),
            ("logic signal;", "($clog2(8) ? signal : 0)"),
            ("logic signal;", "($clog2(1) ? 0 : signal)"),
            ("logic signal;", "($clog2(signal) ? 1 : 0)"),
            ("string signal;", "($bits(signal) ? 1 : 0)"),
            ("logic signal;", r#"("A":signal:1)"#),
            (
                "string signal;
                 function automatic bit one(); return 1; endfunction
                 function automatic bit choose(); return one(); endfunction",
                "(choose() ? $bits(signal) : 0)",
            ),
            ("string signal;", "$bits(signal)"),
            ("string signal;", "$bits(signal.substr(0, 1))"),
            (
                "string signal; function int f(int x = $bits(signal)); return x; endfunction",
                "f()",
            ),
            (
                "string signal; function int f(); return $bits(signal.substr(0, 1)); endfunction",
                "f()",
            ),
        ] {
            let found = systemverilog(&format!(
                "module leaf; endmodule module top; {declaration} \
                 localparam P = {left} {operator} {rhs}; \
                 if (P == {expected}) begin : invalid leaf u(); end endmodule"
            ));
            let errors = problems(&found, Severity::Error);
            assert!(
                errors
                    .iter()
                    .any(|error| error.contains("`signal` is a variable")),
                "{operator} {rhs}: {}",
                found.render()
            );
            assert_eq!(top_parameter(&found, "P"), None, "{operator} {rhs}");
            assert!(
                found.design.find("top.invalid.u").is_none(),
                "{operator} {rhs}"
            );
        }

        let found = systemverilog(&format!(
            "module leaf; endmodule module top; logic [7:0] signal; string s; \
             function automatic int endless(); return endless(); endfunction \
             function automatic int width_of_signal(); return $bits(signal); endfunction \
             function automatic int local_string_width(); \
                 string s = \"local\"; return $bits(s); endfunction \
             localparam string S = \"abc\"; \
             localparam NESTED = {left} {operator} $bits($bits(s)); \
             localparam STRING_CALL = {left} {operator} $bits(S.substr(0, endless())); \
             localparam DIRECT = {left} {operator} $bits(signal); \
             localparam QUERY = {left} {operator} (1 ? $bits(signal ? 1 : 0) : 0); \
             localparam CALL = {left} {operator} (1 ? endless() : 0); \
             localparam CONDITIONAL = {left} {operator} (1 + 1 ? 1 : signal); \
             localparam BITS_PREDICATE = {left} {operator} ($bits(signal) ? 1 : signal); \
             localparam SIZE_PREDICATE = {left} {operator} ($size(signal) ? 1 : signal); \
             localparam CLOG2_PREDICATE = {left} {operator} ($clog2(8) ? 1 : signal); \
             localparam ZERO_PREDICATE = {left} {operator} ($clog2(1) ? signal : 1); \
             localparam NESTED_CALL_PREDICATE = {left} {operator} ($clog2(endless()) ? 0 : 1); \
             localparam RETURN_TYPE_PREDICATE = {left} {operator} ($bits(endless()) ? 1 : signal); \
             localparam PREDICATE = {left} {operator} (endless() ? 0 : 1); \
             localparam MIN_TYP_MAX = {left} {operator} (signal:1:signal); \
             localparam FIXED_BODY = {left} {operator} width_of_signal(); \
             localparam LOCAL_STRING = {left} {operator} local_string_width(); \
             if (QUERY == {expected} && CALL == {expected} && \
                 BITS_PREDICATE == {expected} && SIZE_PREDICATE == {expected} && \
                 CLOG2_PREDICATE == {expected} && ZERO_PREDICATE == {expected} && \
                 NESTED_CALL_PREDICATE == {expected} && RETURN_TYPE_PREDICATE == {expected}) \
                 begin : valid leaf u(); end endmodule"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{operator}: {}",
            found.render()
        );
        for name in [
            "DIRECT",
            "QUERY",
            "CALL",
            "NESTED",
            "STRING_CALL",
            "CONDITIONAL",
            "BITS_PREDICATE",
            "SIZE_PREDICATE",
            "CLOG2_PREDICATE",
            "ZERO_PREDICATE",
            "NESTED_CALL_PREDICATE",
            "RETURN_TYPE_PREDICATE",
            "PREDICATE",
            "MIN_TYP_MAX",
            "FIXED_BODY",
            "LOCAL_STRING",
        ] {
            assert_eq!(
                top_parameter(&found, name),
                Some(Const::int(expected, 1, false))
            );
        }
        assert!(found.design.find("top.valid.u").is_some(), "{operator}");
    }
}

/// A skipped function call still reads its defaults in the function's own
/// scope, so a variable default is illegal whether or not the call runs
/// (IEEE 1800-2017 §11.4.7, §13.5.3), and nothing it guards is elaborated.
/// A default that only queries the variable's type stays legal.
#[test]
fn skipped_calls_check_their_default_arguments() {
    for (operator, left, expected) in [("&&", 0, 0), ("||", 1, 1), ("->", 0, 1)] {
        let found = systemverilog(&format!(
            "module leaf; endmodule module top; logic signal; \
             function automatic int f(input int x = signal); return x; endfunction \
             localparam P = {left} {operator} f(); \
             if (P == {expected}) begin : invalid leaf u(); end endmodule"
        ));
        let errors = problems(&found, Severity::Error);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("`signal` is a variable")),
            "{operator}: {}",
            found.render()
        );
        assert_eq!(top_parameter(&found, "P"), None, "{operator}");
        assert!(found.design.find("top.invalid.u").is_none(), "{operator}");

        let found = systemverilog(&format!(
            "module leaf; endmodule module top; logic signal; \
             function automatic int f(input int x = $bits(signal)); return x; endfunction \
             localparam P = {left} {operator} f(); \
             if (P == {expected}) begin : valid leaf u(); end endmodule"
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{operator}: {}",
            found.render()
        );
        assert_eq!(
            top_parameter(&found, "P"),
            Some(Const::int(expected, 1, false)),
            "{operator}"
        );
        assert!(found.design.find("top.valid.u").is_some(), "{operator}");
    }
}

/// A skipped array query whose selected bound needs a runtime length is a
/// value read of a variable, so it builds no generate instance; one whose
/// answer is independent of the length does not read it (§11.4.11, §20.7).
#[test]
fn a_skipped_array_query_of_a_runtime_length_reads_the_variable() {
    for (decl, query) in [
        ("string s;", "$size(s)"),
        ("string s;", "$left(s)"),
        ("string s;", "$high(s)"),
        ("int q[$];", "$size(q)"),
        ("int a[];", "$high(a)"),
        ("string s;", "$size(s, idx())"),
        ("string s;", "$left(s, idx())"),
        ("string s;", "$high(s, $bits(idx()))"),
        ("int q[$];", "$high(q, idx())"),
        ("int a[];", "$right(a, $bits(idx()))"),
    ] {
        for (left, operator) in [("0", "&&"), ("1", "||"), ("0", "->")] {
            let found = systemverilog(&format!(
                "module leaf; endmodule module top; {decl} \
                 function automatic bit idx(); return 1; endfunction \
                 localparam A = {left} {operator} {query}; \
                 if (A == {}) begin : g leaf u(); end endmodule",
                u8::from(operator != "&&" || left != "0")
            ));
            assert!(
                problems(&found, Severity::Error)
                    .iter()
                    .any(|error| error.contains("is a variable")),
                "{left} {operator} {query}: {}",
                found.render()
            );
            assert_eq!(top_parameter(&found, "A"), None, "{query}");
            assert!(
                found.design.find("top.g.u").is_none(),
                "{left} {operator} {query}"
            );
        }
    }
    for (query, declaration) in [
        ("$low(s)", ""),
        (
            "$low(s, idx())",
            "function automatic bit idx(); return idx(); endfunction",
        ),
    ] {
        let found = systemverilog(&format!(
            "module leaf; endmodule module top; string s; {declaration} \
             localparam A = 0 && {query}; if (A == 0) begin : g leaf u(); end endmodule"
        ));
        assert!(found.diagnostics.is_empty(), "{query}: {}", found.render());
        assert!(found.design.find("top.g.u").is_some(), "{query}");
    }
    // A dynamic outer dimension can have a fixed inner dimension. Only
    // the former requires the variable's value, even for the same query.
    for (query, selector, needs_length) in [
        ("$size(a, dim())", "int dim(); return 1;", true),
        ("$size(a, dim())", "int dim(); return 2;", false),
        (
            "$size(a, $bits(dim()))",
            "bit [1:0] dim(); return dim();",
            false,
        ),
        (
            "($clog2(8) ? 1 : $size(a, dim()))",
            "int dim(); return dim();",
            false,
        ),
        ("$bits($size(a, dim()))", "int dim(); return dim();", false),
    ] {
        let found = systemverilog(&format!(
            "module leaf; endmodule module top; int a[]; \
             function automatic {selector} endfunction \
             localparam A = 0 && {query}; if (A == 0) begin : g leaf u(); end endmodule"
        ));
        let errors: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|d| d.section != Some(Section::DynamicArrays))
            .collect();
        if needs_length {
            assert!(
                errors
                    .iter()
                    .any(|e| e.message.contains("`a` is a variable")),
                "{query}: {}",
                found.render()
            );
        } else {
            assert!(errors.is_empty(), "{query}: {}", found.render());
        }
        assert_eq!(
            found.design.find("top.g.u").is_some(),
            !needs_length,
            "{query}"
        );
    }
}

/// The bytes of a string cast to real have the same unsigned packed value
/// inside an expression and in a parameter (IEEE 1364-2005 §2.6.1, §4.8.2).
#[test]
fn a_string_to_real_cast_preserves_its_value_in_operators() {
    let found = systemverilog(
        r#"module leaf; endmodule
        module top;
            localparam string S = "A";
            localparam real CAST = real'(S);
            localparam real DIRECT = real'(S) + 1.0;
            localparam real NAMED = CAST + 1.0;
            localparam real NEGATIVE = -real'(S);
            function automatic real calculate(); return real'(S) + 1.0; endfunction
            localparam real CALLED = calculate();
            if (DIRECT == 66.0 && NAMED == DIRECT && NEGATIVE == -65.0 && CALLED == DIRECT)
                begin : correct leaf u(); end
            else begin : wrong leaf u(); end
        endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, expected) in [
        ("CAST", 65.0),
        ("DIRECT", 66.0),
        ("NAMED", 66.0),
        ("NEGATIVE", -65.0),
        ("CALLED", 66.0),
    ] {
        assert_eq!(
            top_parameter(&found, name),
            Some(Const::Real(expected)),
            "{name}"
        );
    }
    assert!(found.design.find("top.correct.u").is_some());
    assert!(found.design.find("top.wrong.u").is_none());
}

/// A failed value read of a conditional leaves its parameter unread, even
/// when the typing evaluator supplies the conditional's result type.
#[test]
fn a_failed_conditional_does_not_supply_a_real_zero_to_generate() {
    let found = systemverilog(
        "module leaf; endmodule module top; real r; \
         localparam P = 1 ? (r ** 1.0) : 7.0; \
         if (P == 0.0) leaf synthesized_zero(); endmodule",
    );
    let errors = problems(&found, Severity::Error);
    assert!(
        errors.iter().any(|error| error.contains("`r`")),
        "{errors:?}"
    );
    assert_eq!(top_parameter(&found, "P"), None);
    assert!(found.design.find("top.synthesized_zero").is_none());
}

/// The step of a loop generate construct is a compound assignment, and its
/// operation is the typing evaluator's reading of the operator over the loop
/// index and the step value (IEEE 1800-2017 §27.4, §10.7), as the operator
/// reads the operands: each in its own type, an arithmetic, a bitwise or a
/// shift operator. A plain assignment reads its value as a constant
/// expression, `i++` and `i--` step by one, and a step that gives no integer
/// is reported at the step.
#[test]
fn generate_loop_steps_read_their_compound_assignment_through_the_typing_layer() {
    for (header, iterations) in [
        ("i = 0; i < 10; i += 2", vec![0, 2, 4, 6, 8]),
        ("i = 0; i < 4; i++", vec![0, 1, 2, 3]),
        ("i = 4; i > 0; i--", vec![4, 3, 2, 1]),
        ("i = 0; i < 10; i = i + 3", vec![0, 3, 6, 9]),
        (
            "i = 100; i > 0; i -= 7",
            vec![100, 93, 86, 79, 72, 65, 58, 51, 44, 37, 30, 23, 16, 9, 2],
        ),
        ("i = 1; i < 10; i *= 2", vec![1, 2, 4, 8]),
        ("i = 64; i > 0; i /= 3", vec![64, 21, 7, 2]),
        ("i = 100; i > 20; i %= 30", vec![100]),
        ("i = 1; i < 10; i <<= 2", vec![1, 4]),
        ("i = 64; i > 0; i >>= 2", vec![64, 16, 4, 1]),
        ("i = -64; i < -1; i >>>= 2", vec![-64, -16, -4]),
        ("i = 6; i <= 6; i |= 1", vec![6]),
        ("i = 7; i > 3; i &= 3", vec![7]),
        ("i = 5; i != 0; i &= i - 1", vec![5, 4]),
        ("i = 1; i < 5; i ^= 6", vec![1]),
        ("i = 0; i < 6; i += 8'd3 & 3", vec![0, 3]),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  for (genvar {header}) begin : g\n    wire w;\n  end\nendmodule\n"
        ));
        assert!(found.diagnostics.is_empty(), "{header}: {}", found.render());
        let mut generated: Vec<_> = found
            .design
            .scopes()
            .iter()
            .filter_map(|scope| {
                scope
                    .name
                    .strip_prefix("g[")
                    .map(|index| index.strip_suffix(']').unwrap().parse::<i64>().unwrap())
            })
            .collect();
        generated.sort_unstable();
        let mut expected = iterations;
        expected.sort_unstable();
        assert_eq!(generated, expected, "{header}");
    }
    // A step that gives no integer is reported at the step, after the first
    // iteration, and the loop generates no second one.
    for (step, message) in [
        (
            "i += 1.5",
            "the step of the loop generate construct is not a constant integer",
        ),
        (
            "i += S",
            "a string operand of this operator (IEEE 1364-2005 §5.4; IEEE 1800 clause 11) is not \
             elaborated yet",
        ),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  localparam string S = \"a\";\n  \
             for (genvar i = 0; i < 4; {step}) begin : g\n    wire w;\n  end\nendmodule\n"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{step}: {}", found.render());
        assert!(errors[0].contains(message), "{step}: {errors:?}");
        assert!(found.design.find("top.g[0]").is_some(), "{step}");
        assert!(found.design.find("top.g[1]").is_none(), "{step}");
    }
}

/// Every scope of elaboration that evaluates a constant has the typing
/// layer's evaluator read an index of a string (#516): a parameter
/// initializer, a declaration bound of the lowering pass and a `$display`
/// probe. Each reads the byte `getc` returns, with its index cut to the
/// `int` of `getc` (IEEE 1800-2017 §6.16, Table 6-9; §6.16.3).
#[test]
fn every_scope_of_elaboration_reads_an_index_of_a_string_through_the_typing_layer() {
    let program = concat!(
        "module top;\n",
        "  localparam string S = \"ab\";\n",
        "  localparam P = S[1];\n",
        "  localparam Q = S[64'h1_0000_0001];\n",
        "  wire [S[0] + 7:S[0]] w;\n",
        "  initial $display(\"%m %0d %0d\", S[1], S[64'h1_0000_0001]);\n",
        "endmodule\n",
    );
    let found = systemverilog(program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let byte = Const::Int {
        value: Vec4::from_u128(8, 98),
        signed: true,
    };
    for name in ["P", "Q"] {
        assert_eq!(top_parameter(&found, name), Some(byte.clone()), "{name}");
    }
    // The declaration bounds are [104:97].
    let w = found.design.object(object(&found, "top.w"));
    assert_eq!(found.design.r#type(w.ty).width(), Some(8));

    let lines = iapyx::elab::probe::lines(
        vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(program),
        )],
        Some("top"),
    );
    assert_eq!(lines.unwrap(), ["top 98 98"]);
}

#[test]
fn string_index_in_a_declaration_bound_records_the_constant_function() {
    let found = systemverilog(
        r#"module top;
            localparam string S = "ab";
            function int idx(); return 1; endfunction
            wire [S[idx()]:0] w;
        endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let w = found.design.object(object(&found, "top.w"));
    assert_eq!(found.design.r#type(w.ty).width(), Some(99));
}

#[test]
fn a_type_query_in_a_string_index_checks_its_functions_without_running_them() {
    // These queries need only the fixed return type (IEEE 1800-2017 §6.23, §20.6.2, §20.7).
    // Elaborate each declaration alone so one use cannot mask a missed function.
    for declaration in [
        "localparam P = S[$bits(idx())]; wire [P:0] w;",
        "wire [S[$bits(idx())]:0] w;",
        "wire [S[$size(idx())]:0] w;",
        "wire [S[type(idx())'(1)]:0] w;",
        "wire [(1 ? S[$bits(idx())] : 5):0] w;",
        "wire [S[1 ? $bits(idx()) : 0]:0] w;",
    ] {
        let found = systemverilog(&format!(
            r#"module top;
                localparam string S = "ab";
                function automatic bit spin(); while (1) ; return 0; endfunction
                function automatic bit [0:0] idx(); return spin(); endfunction
                {declaration}
            endmodule"#
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{declaration}\n{}",
            found.render()
        );
        let w = found.design.object(object(&found, "top.w"));
        assert_eq!(found.design.r#type(w.ty).width(), Some(99), "{declaration}");
    }
}

#[test]
fn a_type_query_in_a_string_index_reports_an_error_in_a_referenced_function() {
    let found = systemverilog(
        r#"module top;
            localparam string S = "ab";
            function automatic bit bad(); bit [MISSING:0] v; return 0; endfunction
            function automatic bit idx(); return bad(); endfunction
            wire [S[$bits(idx())]:0] w;
        endmodule"#,
    );
    let errors = problems(&found, Severity::Error);
    assert_eq!(errors.len(), 1, "{}", found.render());
    assert!(
        errors[0].contains("`MISSING` is not a name this scope knows"),
        "{}",
        found.render()
    );
}

/// A concatenation or a replication at the top of a typed parameter's
/// initializer is read in the type of the parameter (IEEE 1800-2017 §6.20.2),
/// where a `$bits` of a call needs only the return type (§20.6): elaboration
/// records the function the query names and checks its body without running
/// it (§13.4.3). Icarus Verilog 13.0 prints 32 and 2097184 for the two
/// initializers, and Verilator 5.050 accepts both with `--lint-only`.
#[test]
fn a_type_query_in_a_typed_concatenation_or_replication_records_its_function() {
    // Elaborate each initializer alone so one use cannot mask a missed function.
    for (initializer, expected) in [
        ("localparam logic [31:0] R = {32'($bits(g()))};", 32),
        ("localparam logic [31:0] R = {2{16'($bits(g()))}};", 2097184),
        ("localparam logic [31:0] R = 32'($bits(g()));", 32),
    ] {
        let found = systemverilog(&format!(
            r#"module top;
                function automatic int spin(); while (1) ; return 0; endfunction
                function automatic int g(); return spin(); endfunction
                {initializer}
            endmodule"#
        ));
        assert!(
            found.diagnostics.is_empty(),
            "{initializer}\n{}",
            found.render()
        );
        assert_eq!(
            top_parameter(&found, "R"),
            Some(Const::int(expected, 32, false)),
            "{initializer}"
        );
    }
    // A parameter with no written type takes the type of the expression.
    let found = systemverilog(
        r#"module top;
            function automatic int g(); return 4; endfunction
            localparam R = {$bits(g())};
        endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(top_parameter(&found, "R"), Some(Const::int(32, 32, false)));
}

#[test]
fn a_type_query_in_a_typed_concatenation_reports_an_error_in_its_function() {
    for initializer in [
        "localparam logic [31:0] R = {32'($bits(g()))};",
        "localparam logic [31:0] R = {2{16'($bits(g()))}};",
    ] {
        let found = systemverilog(&format!(
            r#"module top;
                function automatic int bad(); bit [MISSING:0] v; return 0; endfunction
                function automatic int g(); return bad(); endfunction
                {initializer}
            endmodule"#
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{initializer}\n{}", found.render());
        assert!(
            errors[0].contains("`MISSING` is not a name this scope knows"),
            "{initializer}\n{}",
            found.render()
        );
    }
}

#[test]
fn an_untaken_string_index_checks_its_function_without_running_it() {
    // IEEE 1800-2017 §11.4.11, §13.4.3. Use separate scopes so a function
    // checked in the parameter initializer cannot mask a missed bound check.
    for declaration in [
        "localparam P = 1 ? 8'd5 : S[idx()]; wire [P:0] w;",
        "wire [(0 ? S[idx()] : 8'd5):0] w;",
    ] {
        let found = systemverilog(&format!(
            r#"module top;
                localparam string S = "ab";
                function int idx(); while (1) ; return 1; endfunction
                {declaration}
            endmodule"#
        ));
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let w = found.design.object(object(&found, "top.w"));
        assert_eq!(found.design.r#type(w.ty).width(), Some(6), "{declaration}");
    }
}

#[test]
fn an_untaken_string_index_reports_a_type_error_in_its_function() {
    for declaration in [
        "localparam P = 1 ? 8'd5 : S[bad()];",
        "wire [(1 ? 8'd5 : S[bad()]):0] w;",
    ] {
        let found = systemverilog(&format!(
            r#"module top;
                localparam string S = "ab";
                function int bad(); bit [MISSING:0] x; return 1; endfunction
                {declaration}
            endmodule"#
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "{}", found.render());
        assert!(
            errors[0].contains("`MISSING` is not a name this scope knows"),
            "{}",
            found.render()
        );
    }
}

#[test]
fn a_string_index_requires_constant_values_only_in_selected_arms() {
    // A known condition types both arms and evaluates the selected one
    // (IEEE 1800-2017 §11.4.11), including a conditional in a string index.
    // Verilator 5.054 reads 5 for the skipped index and 98 for S[1 ? 1 : v].
    for (skipped, selected, diagnostic, expected) in [
        ("1 ? 5 : S[v]", "0 ? 5 : S[v]", "`v` is a variable:", 5),
        ("S[1 ? 1 : v]", "S[0 ? 1 : v]", "`v` is a variable:", 98),
        (
            "1 ? 5 : S[N[v]]",
            "0 ? 5 : S[N[v]]",
            "`v` is a variable:",
            5,
        ),
        (
            "1 ? 5 : S[I]",
            "0 ? 5 : S[I]",
            "`I` is a specparam: its value is unavailable",
            5,
        ),
        (
            "S[1 ? 1 : I]",
            "S[0 ? 1 : I]",
            "`I` is a specparam: its value is unavailable",
            98,
        ),
        (
            "1 ? S[1 ? 1 : v] : 5",
            "1 ? S[0 ? 1 : v] : 5",
            "`v` is a variable:",
            98,
        ),
    ] {
        let elaborate = |declaration: &str| {
            systemverilog(&format!(
                r#"module top;
                    localparam string S = "ab";
                    localparam [1:0] N = 2'b10;
                    int v;
                    specparam I = 1;
                    {declaration}
                endmodule"#
            ))
        };
        let found = elaborate(&format!("localparam int P = {skipped};"));
        assert!(
            found.diagnostics.is_empty(),
            "{skipped}\n{}",
            found.render()
        );
        assert_eq!(
            top_parameter(&found, "P"),
            Some(Const::int(expected, 32, true))
        );

        let found = elaborate(&format!("wire [({skipped}):0] w;"));
        assert!(
            found.diagnostics.is_empty(),
            "{skipped}\n{}",
            found.render()
        );
        let w = found.design.object(object(&found, "top.w"));
        assert_eq!(found.design.r#type(w.ty).width(), Some(expected + 1));

        for declaration in [
            format!("localparam P = {selected};"),
            format!("wire [({selected}):0] w;"),
        ] {
            let found = elaborate(&declaration);
            let errors = problems(&found, Severity::Error);
            assert!(
                errors.iter().any(|error| error.contains(diagnostic)),
                "{declaration}\n{}",
                found.render()
            );
        }
    }
}

/// The mathematical functions and the conversions between an integer and a
/// real give one value in each use (#524): elaboration reads a parameter
/// initializer through the typing layer's evaluator, in the scope of the
/// call, and a constant function that returns the same expression runs in
/// the typing layer; the typing layer reading the same declarations gives
/// it too. An `x` or a `z` bit of an integral argument reads 0 where it
/// becomes a real (IEEE 1364-2005 §4.8.2, §17.11, §17.4), as Icarus Verilog
/// 13.0 and Verilator 5.054 read it. A call neither layer reads is one
/// verdict in both: the same words at the argument, and no value. A string
/// parameter and a type parameter are no number (IEEE 1800-2017 §20.4,
/// §20.8, §6.16, §6.20.3), `$itor` takes an integer (IEEE 1364-2005 §17.4),
/// and a system function takes no named argument (IEEE 1800-2017 Annex
/// A.8.2); `docs/elaboration-coverage.md` records where the references
/// read otherwise.
/// A real NaN keeps the value the base gave inside a numeric call: `NAN !=
/// NAN` is 1 and `NAN` is a true condition, as Icarus Verilog 13.0 and
/// Verilator 5.050 print them.
#[test]
fn a_real_nan_compares_and_tests_the_same_inside_a_numeric_call() {
    let found = systemverilog(
        "module top;\n  localparam real NAN = $sqrt(-1.0);\n  \
         localparam A = NAN != NAN, B = $itor(NAN != NAN), C = $sqrt(NAN != NAN), \
         D = NAN ? 1 : 2, E = $rtoi(NAN ? 1 : 2), F = $sqrt(NAN ? 1 : 2);\nendmodule\n",
    );
    assert!(
        problems(&found, Severity::Error).is_empty(),
        "{}",
        found.render()
    );
    // Every one of the six reads 1 (or 1.0): the base values.
    for name in ["A", "B", "C", "D", "E", "F"] {
        let value = match top_parameter(&found, name).unwrap() {
            Const::Real(value) => value,
            other => typed_constant(&other).to_i128().unwrap() as f64,
        };
        assert_eq!(value, 1.0, "{name}");
    }
}

#[test]
fn mathematical_functions_and_conversions_give_one_value_in_parameter_and_constant_function_use() {
    use iapyx::typing::{Binding, Diagnostics, Evaluator};

    let probes: &[(&str, &str)] = &[
        ("$ln(\"A\")", "real"),
        ("$ln(8'hx1)", "real"),
        ("$ln(X)", "real"),
        ("$pow(X, 3)", "real"),
        ("$floor(-1.5)", "real"),
        ("$sqrt($pow(3, 2))", "real"),
        ("$itor(\"A\")", "real"),
        ("$itor(8'hx1)", "real"),
        ("$itor(X)", "real"),
        ("$itor(N)", "real"),
        ("$rtoi(-2.5)", "integer"),
        ("$rtoi(8'hx1)", "integer"),
        ("$realtobits(-2.0)", "time"),
        ("$realtobits(X)", "time"),
        ("$bitstoreal(64'h7ff0000000000000)", "real"),
        // A real NaN compares and tests as in IEEE 754, nested in a call or not.
        ("NAN != NAN", "logic"),
        ("$itor(NAN != NAN)", "real"),
        ("$sqrt(NAN != NAN)", "real"),
        ("$rtoi(NAN == NAN)", "integer"),
        ("NAN ? 1 : 2", "integer"),
        ("$rtoi(NAN ? 1 : 2)", "integer"),
        ("$sqrt(NAN ? 1 : 2)", "real"),
    ];
    for (expression, returns) in probes {
        let declarations = format!(
            "function automatic {returns} family(); return {expression}; endfunction\n  \
             localparam PROBE = {expression}, VIA = family();"
        );
        let found = systemverilog(&format!(
            "module top;\n  {EVALUATOR_PROBE_DECLARATIONS}{declarations}\nendmodule\n"
        ));
        assert!(
            problems(&found, Severity::Error).is_empty(),
            "`{expression}`: {}",
            found.render()
        );
        let direct =
            top_parameter(&found, "PROBE").unwrap_or_else(|| panic!("`{expression}` has no value"));
        assert_eq!(
            top_parameter(&found, "VIA"),
            Some(direct.clone()),
            "`{expression}` through a constant function"
        );

        let scope = typing::scope_of_sv(&format!("{EVALUATOR_PROBE_DECLARATIONS}{declarations}\n"));
        for name in ["PROBE", "VIA"] {
            let Binding::Value {
                value: Some(typed), ..
            } = scope
                .get(name)
                .unwrap_or_else(|| panic!("`{expression}`: `{name}` names nothing"))
            else {
                panic!("`{expression}`: `{name}` has no value in the typing layer");
            };
            assert_eq!(
                typed_constant(&direct),
                *typed,
                "`{expression}` as `{name}` in the typing layer"
            );
            // The same expression read on its own, not as a parameter.
            if name == "PROBE" {
                let node = typing::expr_sv(expression);
                let mut diagnostics = Diagnostics::new();
                let on_its_own = Evaluator::new(&scope, &mut diagnostics).evaluate(&node, None);
                assert!(
                    !diagnostics.has_errors(),
                    "`{expression}`: {:?}",
                    diagnostics.messages()
                );
                assert_eq!(
                    on_its_own.as_ref(),
                    Some(typed),
                    "`{expression}` read on its own"
                );
            }
        }
    }

    // A call neither layer reads: the same words, and no value.
    const NUMBER: &str = "needs an integral or a real argument";
    const INTEGER: &str = "needs an integral argument";
    for (expression, message) in [
        ("$ln(S)", format!("`$ln` {NUMBER}, and this is a string")),
        (
            "$itor(S)",
            format!("`$itor` {INTEGER}, and this is a string"),
        ),
        (
            "$rtoi(S)",
            format!("`$rtoi` {NUMBER}, and this is a string"),
        ),
        (
            "$realtobits(S)",
            format!("`$realtobits` {NUMBER}, and this is a string"),
        ),
        (
            "$bitstoreal(S)",
            format!("`$bitstoreal` {INTEGER}, and this is a string"),
        ),
        ("$itor(R)", format!("`$itor` {INTEGER}, and this is a real")),
        ("$ln(T)", format!("`$ln` {NUMBER}, and this is a type")),
        ("$itor(T)", format!("`$itor` {INTEGER}, and this is a type")),
        ("$rtoi(T)", format!("`$rtoi` {NUMBER}, and this is a type")),
        (
            "$realtobits(T)",
            format!("`$realtobits` {NUMBER}, and this is a type"),
        ),
        ("$ln(int)", format!("`$ln` {NUMBER}, and this is a type")),
        (
            "$itor(int)",
            format!("`$itor` {INTEGER}, and this is a type"),
        ),
        ("$ln(.x(1.0))", "`$ln` takes no named argument".to_owned()),
        ("$itor(.x(1))", "`$itor` takes no named argument".to_owned()),
    ] {
        let found = systemverilog(&format!(
            "module top;\n  {EVALUATOR_PROBE_DECLARATIONS}\n  localparam PROBE = {expression};\nendmodule\n"
        ));
        let errors = problems(&found, Severity::Error);
        assert_eq!(errors.len(), 1, "`{expression}`: {}", found.render());
        assert!(errors[0].ends_with(&message), "`{expression}`: {errors:?}");
        assert_eq!(found.diagnostics[0].code, Code::Parameter, "`{expression}`");
        assert!(
            top_parameter(&found, "PROBE").is_none(),
            "`{expression}` gives no value in elaboration"
        );

        let scope = typing::scope_of_sv(EVALUATOR_PROBE_DECLARATIONS);
        let node = typing::expr_sv(expression);
        let mut diagnostics = Diagnostics::new();
        let value = Evaluator::new(&scope, &mut diagnostics).evaluate(&node, None);
        assert_eq!(
            value, None,
            "`{expression}` gives no value in the typing layer"
        );
        assert_eq!(diagnostics.messages(), [message], "`{expression}`");
    }
}

#[test]
fn a_string_index_allows_type_queries_in_untaken_arms() {
    // $bits asks for the declared type of its operand (IEEE 1800-2017 §20.6.2).
    let found = systemverilog(
        r#"module top;
            localparam string S = "ab";
            bit v;
            localparam P = 1 ? 5 : S[$bits(v)];
            localparam Q = S[1 ? $bits(v) : $bits(1 ? 1 : v)];
            wire [P:0] w;
            wire [Q:0] x;
            wire [(1 ? 5 : S[$bits(v)]):0] y;
        endmodule"#,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (name, width) in [("top.w", 6), ("top.x", 99), ("top.y", 6)] {
        let net = found.design.object(object(&found, name));
        assert_eq!(found.design.r#type(net.ty).width(), Some(width), "{name}");
    }
}

#[test]
fn string_index_in_a_probe_reads_the_type_of_the_block_variable() {
    let program = r#"module top;
        localparam string S = "abc";
        localparam int v = 0;
        localparam int W = 1;
        initial begin : b
            bit v;
            $display("%m %0d", S[$bits(v)]);
            begin : inner_b
                localparam int W = 2;
                bit [W-1:0] v;
                $display("%m %0d", S[$bits(v)]);
            end
        end
    endmodule"#;
    assert_eq!(
        block_probe(program).unwrap(),
        ["top.b 98", "top.b.inner_b 99"]
    );
}

#[test]
fn string_index_in_a_probe_reads_a_specparam_subject_to_declaration_order() {
    let program = r#"module top;
        localparam string S = "ab";
        specparam I = 1;
        initial $display("%m %0d", S[I]);
        initial $display("%m %0d", S[J]);
        initial $display("%m %0d %0d", 1 ? 5 : S[I], S[1 ? 0 : I]);
        specify specparam J = 0; endspecify
    endmodule"#;
    assert_eq!(
        block_probe(program).unwrap(),
        ["top 98", "top 97", "top 5 97"]
    );

    let program = r#"module top;
        localparam string S = "ab";
        initial $display("%m %0d", S[I]);
        specparam I = 1;
    endmodule"#;
    assert!(block_probe(program)
        .unwrap_err()
        .contains("`I` is used before its specparam declaration"));

    let found = systemverilog(
        r#"module top;
            localparam string S = "ab";
            specparam I = 1;
            wire [S[I]:0] w;
        endmodule"#,
    );
    assert!(found
        .render()
        .contains("`I` is a specparam: its value is unavailable"));
}

// ---- The probes of the retired standalone evaluator, read where a constant is read ----
//
// The tests below held the public standalone evaluator, `iapyx::elab::eval`,
// over a caller-defined scope that implemented `Constants` (#511, #513 to
// #526). Elaboration has one reader of a constant expression now, the typing
// layer's evaluator over the scope of the instance (#526), so each probe is
// read as the value of a `localparam` of a module that declares what that
// scope supplied. The assertions that counted the callbacks the scope was
// asked for were the adapter's own and have no reader to count.

/// Reads each expression of `expressions` as the value of an untyped
/// `localparam R<n>` of `module top;`, after `declarations`, and gives the
/// elaboration and the parameters' values in order.
fn parameter_values(declarations: &str, expressions: &[&str]) -> (Elaborated, Vec<Option<Const>>) {
    parameter_values_typed(declarations, expressions, "")
}

/// [`parameter_values`] where each parameter has the written type `typed`.
fn parameter_values_typed(
    declarations: &str,
    expressions: &[&str],
    typed: &str,
) -> (Elaborated, Vec<Option<Const>>) {
    let mut source = format!("module top;\n{declarations}\n");
    for (index, expression) in expressions.iter().enumerate() {
        if typed.is_empty() {
            source.push_str(&format!("  localparam R{index} = {expression};\n"));
        } else {
            source.push_str(&format!("  localparam {typed} R{index} = {expression};\n"));
        }
    }
    source.push_str("endmodule\n");
    let found = systemverilog(&source);
    let values = (0..expressions.len())
        .map(|index| {
            match &found
                .design
                .object(object(&found, &format!("top.R{index}")))
                .kind
            {
                ObjKind::Param { value, .. } => value.clone(),
                other => panic!("top.R{index} is {other:?}"),
            }
        })
        .collect();
    (found, values)
}

/// An integral constant of `width` bits, two's complement for a signed one.
fn constant(value: i128, width: u32, signed: bool) -> Const {
    Const::int(value as u64, width, signed)
}

/// A signed `int` constant.
fn int_const(value: i128) -> Const {
    constant(value, 32, true)
}

/// The errors of an elaboration, as `position: message`.
fn errors_of(found: &Elaborated) -> Vec<String> {
    problems(found, Severity::Error)
}

/// The values of parameters as the integers they hold, `None` for any other
/// constant.
fn ints(values: &[Option<Const>]) -> Vec<Option<u128>> {
    values
        .iter()
        .map(|value| {
            value
                .as_ref()
                .and_then(Const::bits)
                .and_then(|bits| bits.to_u128())
        })
        .collect()
}

#[test]
fn casts_read_where_a_constant_is_read_give_one_value() {
    // The probes of the cast family: a size cast, the signedness functions,
    // a cast to `int`, to `real` and to `string`, over a parameter, a type
    // parameter, a string, a query, a concatenation and a conditional that
    // leaves a division by zero untaken (IEEE 1800-2017 §6.24, §11.7, §5.9,
    // §6.16, §11.4.11).
    let (found, values) = parameter_values(
        "localparam P = 4; localparam string S = \"AB\"; localparam int M[0:0][0:0] = '{'{1}};\n\
         localparam type T = byte;\n",
        &[
            "4'(8'hAB)",
            "$signed(4'hF)",
            "$unsigned(-1)",
            "(P + 1)'(8'hAB)",
            "$signed(P'(8'hFF))",
            "int'(2.5)",
            "int'($clog2(2 + (3 inside {3})))",
            "T'(300)",
            "real'(P)",
            "int'($bitstoshortreal(32'h40000000))",
            "int'(P[2])",
            "int'(S[1])",
            "int'(S.len())",
            "int'({2'b10, 2'b11})",
            "string'(65)",
            "1 ? 7 : int'(1 / 0)",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(constant(11, 4, false)),
            Some(constant(15, 4, true)),
            Some(constant(u32::MAX.into(), 32, false)),
            Some(constant(11, 5, false)),
            Some(constant(15, 4, true)),
            Some(int_const(3)),
            Some(int_const(2)),
            Some(constant(44, 8, true)),
            Some(Const::Real(4.0)),
            Some(int_const(2)),
            Some(int_const(1)),
            Some(int_const(66)),
            Some(int_const(2)),
            Some(int_const(11)),
            Some(Const::Str(b"A".to_vec())),
            Some(int_const(7)),
        ]
    );

    // A size that is not a positive constant integer is an error at the
    // size, and the operand is not read (§6.24.1).
    let (found, values) = parameter_values("", &["0'(NOPE)"]);
    assert_eq!(values, [None]);
    let errors = errors_of(&found);
    assert!(
        has(
            &errors,
            "the size of a cast shall be a positive constant integer"
        ),
        "{}",
        found.render()
    );
    assert_eq!(errors.len(), 1, "{}", found.render());
    assert!(
        found.diagnostics[0]
            .loc
            .is_some_and(|loc| found.design.sources().text(loc) == Some("0")),
        "{}",
        found.render()
    );

    // The operand of a cast to `real` shall be an integral value, a real or
    // a string (§6.24.1): an element of an array of arrays is an array.
    let (found, values) =
        parameter_values("localparam int M[0:0][0:0] = '{'{1}};\n", &["real'(M[0])"]);
    assert_eq!(values, [None]);
    let errors = errors_of(&found);
    assert!(
        has(&errors, "the operand of a cast to `real`"),
        "{}",
        found.render()
    );
    assert!(
        found.diagnostics[0]
            .loc
            .is_some_and(|loc| found.design.sources().text(loc) == Some("M[0]")),
        "{}",
        found.render()
    );
}

#[test]
fn bit_queries_read_membership_and_wildcard_equality_operands() {
    // A bit-vector query takes an `inside` expression, a wildcard equality
    // and a streaming concatenation for its operand (IEEE 1800-2017 §20.9,
    // §11.4.13, §11.4.14).
    let (found, values) = parameter_values(
        "",
        &[
            "$countones(int'(1) inside {1,2})",
            "$countbits(int'(1) inside {1,2}, 1'b1)",
            "$onehot(int'(1) inside {1,2})",
            "$onehot0(int'(1) inside {1,2})",
            "$isunknown(int'(1) inside {1,2})",
            "$countones(!(1 inside {[$signed(2):int'(3)]}))",
            "$countones(int'(1) inside {2,3})",
            "$countbits(2'b10, {1'b1} inside {1})",
            "$isunknown(1'bx inside {$unsigned(1'b1)})",
            "$countones(int'(3) ==? 2'b1?)",
            "$countones({<<{4'(3)}})",
            "$countones(string'(65) == \"A\")",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        ints(&values),
        [1, 1, 1, 1, 0, 1, 0, 1, 1, 1, 2, 1].map(|value| Some(value as u128))
    );
}

/// All three expressions of a `min:typ:max` are checked, and only the
/// typical one gives the value, in the width the context around it gives
/// (IEEE 1800-2017 §11.11, §5.7.1).
#[test]
fn queries_type_all_three_min_typ_max_expressions() {
    let (found, values) = parameter_values(
        "",
        &[
            "$countones((8'd0:'1:8'd0))",
            "$countones((8'(0):'1:8'd0))",
            "$countones((8'd0:'1:8'(0)))",
            "$onehot((8'(0):'1:8'd0))",
            "$countbits((8'd0:'1:8'(0)), 1'b1)",
            "$countones(int'((8'(0):'1:8'd0)))",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        ints(&values),
        [1, 1, 1, 1, 1, 32].map(|value| Some(value as u128))
    );

    // A name the scope does not know is an error in the minimum and in the
    // maximum as well, at the name (§11.11: each is a constant expression).
    for expression in [
        "$countones((int'(0):1:missing))",
        "$countones((missing:1:int'(0)))",
        "int'((int'(0):1:missing))",
    ] {
        let (found, values) = parameter_values("", &[expression]);
        assert_eq!(values, [None], "{expression}");
        let errors = errors_of(&found);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("`missing` is not a name this scope knows")),
            "{expression}: {errors:?}"
        );
        assert!(
            found.diagnostics.iter().all(|diagnostic| diagnostic
                .loc
                .is_some_and(|loc| { found.design.sources().text(loc) == Some("missing") })),
            "{expression}: {}",
            found.render()
        );
    }
}

/// A name or a function call in the typical arm still requires the other
/// arms to type-check, in both an initializer and a constant function.
#[test]
fn min_typ_max_reports_an_unknown_name_in_an_unselected_arm() {
    for (expression, declarations) in [
        ("(missing : (P) : 0)", "localparam P = 7;"),
        (
            "(0 : f() : missing)",
            "function automatic int f(); return 7; endfunction",
        ),
    ] {
        let function = format!(
            "{declarations} function automatic int read_it(); return {expression}; endfunction"
        );
        for (found, values) in [
            parameter_values(declarations, &[expression]),
            parameter_values(&function, &["read_it()"]),
        ] {
            assert_eq!(values, [None], "{expression}: {}", found.render());
            assert!(
                found.diagnostics.iter().any(|diagnostic| {
                    diagnostic.message.contains("`missing`")
                        && diagnostic
                            .loc
                            .is_some_and(|loc| found.design.sources().text(loc) == Some("missing"))
                }),
                "{expression}: {}",
                found.render()
            );
        }
    }
}

/// Of a `min:typ:max` only the typical expression gives the value, so a
/// call it holds runs and a call the minimum or the maximum holds does not
/// (IEEE 1800-2017 §11.11).
#[test]
fn min_typ_max_only_reads_the_typical_call() {
    let recursive = "function automatic int g(); return g(); endfunction";
    let (found, values) = parameter_values(
        &format!("function automatic int f(); return 9; endfunction\n{recursive}"),
        &[
            "(f():3:g())",
            "+(f():3:g())",
            "1 + (f():3:g())",
            "^(f():3:g())",
            "$countones((f():3:g()))",
            "int'((f():3:g()))",
            "+((1 ? f() : g()):3:g())",
            "+(g():f():g())",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(int_const(3)),
            Some(int_const(3)),
            Some(int_const(4)),
            Some(constant(0, 1, false)),
            Some(int_const(2)),
            Some(int_const(3)),
            Some(int_const(3)),
            Some(int_const(9)),
        ]
    );

    // Each skipped call is the only use outside the function itself.
    for expression in ["(g():3:0)", "(0:3:g())"] {
        let (found, values) = parameter_values(recursive, &[expression]);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert_eq!(values, [Some(int_const(3))]);
    }
    let (found, values) = parameter_values(recursive, &["(0:g():0)"]);
    assert_eq!(values, [None]);
    assert!(
        has(&errors_of(&found), "deeper than 64 levels"),
        "{}",
        found.render()
    );
}

#[test]
fn an_operator_reports_each_name_it_cannot_read_at_its_own_use() {
    // Each operand a name gives is reported where the name stands, once a
    // use: the first report does not stand for the second (IEEE 1800-2017
    // §6.20.2).
    for (source, uses) in [
        ("P", 1),
        ("-P", 1),
        ("P + P", 2),
        ("P - P", 2),
        ("P == P", 2),
    ] {
        let (found, values) = parameter_values("", &[source]);
        assert_eq!(values, [None], "{source}");
        let errors: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.contains("`P` is not a name"))
            .collect();
        assert_eq!(errors.len(), uses, "{source}: {}", found.render());
        assert_eq!(
            found.diagnostics.len(),
            uses,
            "{source}: {}",
            found.render()
        );
        assert!(
            errors
                .iter()
                .all(|diagnostic| diagnostic.loc.is_some_and(|loc| found
                    .design
                    .sources()
                    .text(loc)
                    == Some("P"))),
            "{source}: {}",
            found.render()
        );
    }
}

#[test]
fn nested_bit_queries_read_a_constant_function_each() {
    // A bit-vector query nested in another reads the constant function each
    // of them asks for (IEEE 1800-2017 §20.9, §13.4).
    let function = "function automatic int f(); return 4; endfunction\n";
    for operand in [
        "$countones(f())",
        "$countbits(f(), 1'b1)",
        "$onehot(f())",
        "$onehot0(f())",
        "!$isunknown(f())",
    ] {
        let expressions = [
            format!("$countones({operand})"),
            format!("$countones({operand} inside {{1}})"),
            format!("$countones({operand} ==? 1)"),
            format!("$countones({operand} !=? 0)"),
            format!("int'($countones({operand} inside {{1}}))"),
            format!("int'({operand} ==? 1)"),
            format!("$countbits({operand} inside {{1}}, 1'b1)"),
        ];
        let (found, values) = parameter_values(
            function,
            &expressions.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        assert!(
            found.diagnostics.is_empty(),
            "{operand}: {}",
            found.render()
        );
        assert_eq!(ints(&values), [Some(1); 7], "{operand}");
    }
    let (found, values) = parameter_values(
        function,
        &["$countones($countones(f()) inside {$countones(f())})"],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(ints(&values), [Some(1)], "{values:?}");
}

#[test]
fn casts_read_a_constant_function_reached_or_typed() {
    // A cast, a signing function, a size cast and a conditional over a call
    // of a constant function: the call a selected arm or a value read
    // reaches runs, and a call a known condition leaves is typed and not
    // run (IEEE 1800-2017 §11.4.11, §6.24, §11.7).
    let (found, values) = parameter_values(
        "function automatic int f(); return 4; endfunction\n",
        &[
            "int'(f())",
            "int'(0 ? f() : (2 inside {2}))",
            "int'($size(((\"AB\"))))",
            "$bits(((\"AB\")))",
            "1 ? 7 : int'($clog2(f()))",
            "$signed(f())",
            "f()'(8'hAB)",
            "1 ? 7 : int'(f())",
            "int'(0 ? f() : 7)",
            "64'(f() << 32)",
            "int'(1 + $signed(f()))",
            "int'($countones(f()))",
            "int'($countones(f()) inside {1})",
            "$countones(0 ? ($countones(f()) inside {1}) : 0)",
            "f()'({2'b10, 2'b11})",
            "1 ? 7 : f()'(f())",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(int_const(4)),
            Some(int_const(1)),
            Some(int_const(16)),
            Some(int_const(16)),
            Some(int_const(7)),
            Some(int_const(4)),
            Some(constant(11, 4, false)),
            Some(int_const(7)),
            Some(int_const(7)),
            Some(constant(4 << 32, 64, true)),
            Some(int_const(5)),
            Some(int_const(1)),
            Some(int_const(1)),
            Some(int_const(0)),
            Some(constant(11, 4, false)),
            Some(int_const(7)),
        ]
    );
}

#[test]
fn standalone_casts_keep_the_callers_declared_function_dimensions() {
    // The array query functions read the declared bounds of the return type
    // of a constant function, its packed dimensions, without a value of it
    // (IEEE 1800-2017 §20.7, §20.8; #523).
    for (written, cases) in [
        (
            "bit [1:4]",
            vec![
                ("int'($left(f()))", 1u128),
                ("$unsigned($right(f()))", 4),
                ("int'($increment(f()))", u128::from(u32::MAX)),
                ("int'($low((f())))", 1),
                ("int'($high(f()))", 4),
                ("$left(f())'(8'hAB)", 1),
                ("($right(f()) + 1)'(8'hAB)", 11),
            ],
        ),
        (
            "bit [1:2][5:6]",
            vec![
                ("int'($dimensions(f()))", 2),
                ("int'($size(f(),2))", 2),
                ("int'($left(f(),2))", 5),
                ("$right(f(),2)'(8'hAB)", 43),
            ],
        ),
    ] {
        let declarations = format!("function automatic {written} f(); return 0; endfunction\n");
        let (found, values) = parameter_values(
            &declarations,
            &cases
                .iter()
                .map(|(expression, _)| *expression)
                .collect::<Vec<_>>(),
        );
        assert!(
            found.diagnostics.is_empty(),
            "{written}: {}",
            found.render()
        );
        assert_eq!(
            ints(&values),
            cases
                .iter()
                .map(|(_, expected)| Some(*expected))
                .collect::<Vec<_>>(),
            "{written}"
        );
    }
}

#[test]
fn array_queries_keep_the_packed_bounds_of_a_selected_element() {
    // A query of an element of an array parameter reads the packed bounds
    // the element's type declares (IEEE 1800-2017 §20.7, §11.5.1).
    let (found, values) = parameter_values(
        "localparam logic [1:4] A[1:2] = '{3, 3};\n",
        &[
            "$left(A[1])",
            "int'($left(A[1]))",
            "$unsigned($right((A[1])))",
            "int'($increment(A[1]))",
            "int'($unpacked_dimensions(A[1]))",
            "$left(A[1])'(8'hAB)",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        ints(&values),
        [1, 1, 4, u128::from(u32::MAX), 0, 1].map(Some)
    );
}

#[test]
fn casts_and_operators_read_each_construct_a_constant_expression_holds() {
    // A cast, a signing function, a size cast, an operator and a
    // conditional over each construct a constant expression holds: a query
    // of a net's type, a select, a string index, a string method, a
    // mathematical function, a concatenation and a replication (IEEE
    // 1800-2017 §6.24, §11.7, §11.4.12, §20.8, §6.16). A signing function and
    // a size take an integral operand: a real is an error at it (§11.7,
    // §6.24.1).
    let real = |value: f64| Some(Const::Real(value));
    let int = |value: i128| Some(int_const(value));
    let bits = |value: i128, width: u32, signed: bool| Some(constant(value, width, signed));
    // The second and the third of each row are `$signed` and `$unsigned`,
    // which keep the width of the operand (§11.7).
    let signed = |value: i128, width: u32| Some(constant(value, width, true));
    let unsigned = |value: i128, width: u32| Some(constant(value, width, false));
    for (operand, expected) in [
        (
            "$bits(signal)",
            [
                int(8),
                signed(8, 32),
                unsigned(8, 32),
                bits(171, 8, false),
                int(9),
                int(9),
                int(7),
            ],
        ),
        (
            "P[0]",
            [
                int(1),
                signed(1, 1),
                unsigned(1, 1),
                bits(1, 1, false),
                int(2),
                unsigned(2, 32),
                int(7),
            ],
        ),
        (
            "S[0]",
            [
                int(65),
                signed(65, 8),
                unsigned(65, 8),
                bits(171, 65, false),
                int(66),
                int(66),
                int(7),
            ],
        ),
        (
            "S.len()",
            [
                int(4),
                signed(4, 32),
                unsigned(4, 32),
                bits(11, 4, false),
                int(5),
                int(5),
                int(7),
            ],
        ),
        (
            "S.len",
            [
                int(4),
                signed(4, 32),
                unsigned(4, 32),
                bits(11, 4, false),
                int(5),
                int(5),
                int(7),
            ],
        ),
        (
            "$sqrt(4)",
            [int(2), None, None, None, int(3), real(3.0), int(7)],
        ),
        (
            "{1'b1,1'b0}",
            [
                int(2),
                signed(2, 2),
                unsigned(2, 2),
                bits(3, 2, false),
                int(3),
                unsigned(3, 32),
                int(7),
            ],
        ),
        (
            "{2{1'b1}}",
            [
                int(3),
                signed(3, 2),
                unsigned(3, 2),
                bits(3, 3, false),
                int(4),
                unsigned(4, 32),
                int(7),
            ],
        ),
    ] {
        let expressions = [
            format!("int'({operand})"),
            format!("$signed({operand})"),
            format!("$unsigned({operand})"),
            format!("({operand})'(8'hAB)"),
            format!("int'(1 + {operand})"),
            format!("1 + {operand}"),
            format!("1 ? 7 : int'({operand})"),
        ];
        let (found, values) = parameter_values(
            "localparam logic [7:0] signal = 0; localparam int P = 5; localparam string S = \"ABCD\";\n",
            &expressions.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        assert_eq!(values, expected, "{operand}: {}", found.render());
        let errors = expected.iter().filter(|value| value.is_none()).count();
        assert_eq!(
            errors_of(&found).len(),
            errors,
            "{operand}: {}",
            found.render()
        );
    }
    // The short-circuited logical operators check that their skipped operand
    // is a constant expression without reading it (§11.4.7, §11.2.1).
    for operand in [
        "P[0]",
        "P[f()]",
        "S[f()]",
        "S.getc(f())",
        "{f(),8'd1}",
        "{2{f()}}",
        "$rtoi(f())",
    ] {
        for (prefix, expected) in [
            ("1 &&", 1),
            ("0 ||", 1),
            ("1 ->", 1),
            ("0 &&", 0),
            ("1 ||", 1),
            ("0 ->", 1),
        ] {
            let expression = format!("{prefix} {operand}");
            // A function no constant expression calls is reported as not
            // read, so the module declares `f` only for an operand that
            // calls it.
            // `f()` is 2, so `P[2]` is the one bit of `5` and each operand
            // is true (§11.4.7).
            let function = if operand.contains("f()") {
                "function automatic int f(); return 2; endfunction\n"
            } else {
                ""
            };
            let declarations =
                format!("localparam int P = 5; localparam string S = \"ABCD\";\n{function}");
            let (found, values) = parameter_values(&declarations, &[&expression]);
            assert!(
                found.diagnostics.is_empty(),
                "{expression}: {}",
                found.render()
            );
            assert_eq!(ints(&values), [Some(expected)], "{expression}");
        }
    }
    let (found, values) = parameter_values(
        "localparam bit [3:0] signal = 0;\n",
        &["$bits(signal)'(8'hAB)"],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(ints(&values), [Some(11)]);
    // An `inside` over a range of a select is read where it is reached, and
    // typed where a known condition leaves it.
    let (found, values) = parameter_values(
        "localparam int P = 7;\n",
        &[
            "$countones(P[1:0] inside {[3:5]})",
            "$countones(1 ? 0 : (P[1:0] inside {[3:5]}))",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(ints(&values), [Some(1), Some(0)]);
}

#[test]
fn casts_read_each_literal_in_the_scale_of_time_of_the_module() {
    // A time literal, a string literal and an unbased literal inside a cast
    // or a query are read by the one reader of a literal, in the scale of
    // time of the module (IEEE 1800-2017 §5.8, §5.9, §5.7.1): `10ns` is one
    // in a module of `10ns/1ns`.
    let expressions = [
        "real'(10ns)",
        "int'(10ns)",
        "int'(10ns + 1)",
        "int'(1 ? \"A\" : \"B\")",
        "(int'(10ns))'(8'hAB)",
        "4'(8'hAB)",
        "8'('1)",
        "$signed($clog2(10ns))",
        "$unsigned($clog2(10ns))",
        "$signed(\"A\")",
        "$unsigned((\"A\"))",
    ];
    let mut source = String::from("`timescale 10ns/1ns\nmodule top;\n");
    for (index, expression) in expressions.iter().enumerate() {
        source.push_str(&format!("  localparam R{index} = {expression};\n"));
    }
    source.push_str("endmodule\n");
    let found = systemverilog(&source);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        (0..expressions.len())
            .map(|index| top_parameter(&found, &format!("R{index}")))
            .collect::<Vec<_>>(),
        [
            Some(Const::Real(1.0)),
            Some(int_const(1)),
            Some(int_const(2)),
            Some(int_const(65)),
            Some(constant(1, 1, false)),
            Some(constant(11, 4, false)),
            Some(constant(255, 8, false)),
            Some(int_const(0)),
            Some(constant(0, 32, false)),
            Some(constant(65, 8, true)),
            Some(constant(65, 8, false)),
        ],
        "{}",
        found.render()
    );
}

#[test]
fn number_functions_read_a_parameter_argument() {
    // The mathematical functions and the conversions between an integer and
    // a real read a parameter, a literal and a string literal as the packed
    // constant of its characters (IEEE 1364-2005 §17.11, §17.4, §2.6.1;
    // IEEE 1800-2017 §20.8, §20.4, §5.9).
    let (found, values) = parameter_values(
        "localparam N = 9;\n",
        &[
            "$sqrt(9)",
            "$itor(7)",
            "$rtoi(2.75)",
            "$sqrt(N)",
            "$itor(N + 1)",
            "$itor(\"A\")",
            "0 ? $sqrt(N) : 2.0",
            "$pow($sqrt(N), 2)",
            "$bitstoreal($realtobits(2.75))",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(Const::Real(3.0)),
            Some(Const::Real(7.0)),
            Some(int_const(2)),
            Some(Const::Real(3.0)),
            Some(Const::Real(10.0)),
            Some(Const::Real(65.0)),
            Some(Const::Real(2.0)),
            Some(Const::Real(9.0)),
            Some(Const::Real(2.75)),
        ]
    );
    // `$itor` takes an integral argument: a real is an error at it.
    let (found, values) = parameter_values("", &["$itor(2.75)"]);
    assert_eq!(values, [None]);
    let errors = errors_of(&found);
    assert_eq!(errors.len(), 1, "{}", found.render());
    assert!(
        has(
            &errors,
            "`$itor` needs an integral argument, and this is a real"
        ),
        "{}",
        found.render()
    );
    assert!(
        found.diagnostics[0]
            .loc
            .is_some_and(|loc| found.design.sources().text(loc) == Some("2.75")),
        "{}",
        found.render()
    );
}

#[test]
fn operators_read_a_time_literal_in_the_scale_of_time_of_the_module() {
    // An operator reads a time literal in the scale of time of the module
    // (IEEE 1800-2017 §5.8): `1ns` is a thousand in a module of `1ps/1ps`,
    // and an unbased literal and a string literal take the width of the
    // context (§5.7.1, §5.9).
    let expressions = ["1ns", "-1ns", "1ns + 0.0", "-2", "'1 + 2", "\"A\" + 2"];
    let mut source = String::from("`timescale 1ps/1ps\nmodule top;\n");
    for (index, expression) in expressions.iter().enumerate() {
        source.push_str(&format!("  localparam R{index} = {expression};\n"));
    }
    source.push_str("endmodule\n");
    let found = systemverilog(&source);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let values: Vec<_> = (0..expressions.len())
        .map(|index| top_parameter(&found, &format!("R{index}")))
        .collect();
    // The real of a time literal is the magnitude times the ratio of the
    // units, a product of doubles: it is the thousand picoseconds to within
    // the rounding of the product.
    for (value, expected) in values[..3].iter().zip([1000.0, -1000.0, 1000.0]) {
        assert!(
            matches!(value, Some(Const::Real(real)) if (real - expected).abs() < 1e-9),
            "{value:?}"
        );
    }
    assert_eq!(
        &values[3..],
        [
            Some(int_const(-2)),
            Some(constant(1, 32, false)),
            Some(constant(67, 32, false)),
        ]
    );
}

/// A conditional types the call a known condition leaves and reads the call
/// it selects (IEEE 1800-2017 §11.4.11), and a query reads the declared
/// width of a name (§20.6).
#[test]
fn conditionals_read_the_constant_functions_they_select() {
    let (found, values) = parameter_values(
        "function automatic int f(input int n = 0); return 7; endfunction\n\
         localparam [12:0] v = 0;\n",
        &[
            "f()",
            "$clog2(f())",
            "$clog2(f(f()))",
            "$bits(f())",
            "1 ? 4 : $clog2(f())",
            "$clog2(1 ? 4 : f())",
            "1 ? $clog2(f()) : 4",
            "1 ? f() : 0",
            "0 ? f() : 5",
            "$bits(v)",
            "1 ? $bits(v) : 0",
            "0 ? 0 : $bits(f())",
            "1 ? $bits(f() ? 1 : 2) : 0",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        ints(&values),
        [7, 3, 3, 32, 4, 2, 3, 7, 5, 13, 13, 32, 32].map(|value| Some(value as u128))
    );

    for expression in ["$bits(bad)", "1 ? $bits(bad) : 0", "0 ? $bits(bad) : 5"] {
        let (found, values) = parameter_values("", &[expression]);
        assert_eq!(values, [None], "{expression}");
        let errors = errors_of(&found);
        assert_eq!(errors.len(), 1, "{expression}: {}", found.render());
        assert!(
            has(&errors, "`bad` is not a name this scope knows"),
            "{expression}: {errors:?}"
        );
        assert!(
            found.diagnostics[0]
                .loc
                .is_some_and(|loc| found.design.sources().text(loc) == Some("bad")),
            "{expression}: {}",
            found.render()
        );
    }
}

/// A conditional selects a call of a constant function and reads it, in a
/// cast, a signing function, a size cast, a query, a concatenation and under
/// the logical operators; a call a known condition leaves is typed and not
/// run, so it gives no value and reports nothing (IEEE 1800-2017 §11.4.11,
/// §11.4.7, §13.4).
#[test]
fn a_conditional_reads_the_call_it_selects_and_types_the_one_it_leaves() {
    let declarations = "function automatic int f(); return 7; endfunction\n\
                        function automatic int g(); return 7; endfunction\n\
                        function automatic int bits(); return 7; endfunction\n";
    let f_only = "function automatic int f(); return 7; endfunction\n";
    let (found, values) = parameter_values(
        declarations,
        &[
            "f()",
            "1 ? f() : 0",
            "0 ? 0 : f()",
            "(1 ? f() : 0) + 1",
            "f() ? 1 : 2",
            "(f() + 1) ? 1 : 2",
            "1 ? f() + 5 : 0",
            "1 ? (1 ? f() : 0) : 0",
            "1 ? (f() ? f() : 0) : 0",
            "1'bx ? f() : 7",
            "1'bx ? f() : f()",
            "int'(1 ? f() : (2 inside {2}))",
            "$signed(0 ? (2 inside {2}) : f())",
            "int'(1 ? f() ==? 7 : 0)",
            "int'(1 ? int'(f()) : (2 inside {2}))",
            "int'(1 ? $signed(f()) : (2 inside {2}))",
            "int'(1 ? $clog2(f()) : (2 inside {2}))",
            "int'(1 ? $countones(f()) : (2 inside {2}))",
            "int'(1 ? {f()} : (2 inside {2}))",
            "int'(1 ? $clog2(f() + 1) : (2 inside {2}))",
            "int'($size((1 + f())'(3)) ==? 8)",
            "int'($size(f()'(3)) ==? 7)",
            "int'(0 ? 0 : f() !=? 6)",
            "int'(1 ? f() + \"A\" : 0)",
            "1 ? $bits(bits()) : 0",
            "0 ? 0 : $bits(bits())",
            "1 ? int'($bits(bits())) : 0",
            "1 ? $bits(f()) : 5",
            "1 ? $bits(f() ? 1 : 2) : 0",
            "(1 ? f() : 0) + (1 ? g() : 0)",
            "1 ? f() + g() : 0",
            "int'(1 && f())",
            "int'(0 || f())",
            "int'(1 -> f())",
            "1 + (1 && {f()})",
            "1 + (1 && $rtoi(f()))",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        ints(&values),
        [
            7, 7, 7, 8, 1, 1, 12, 7, 7, 7, 7, 7, 7, 1, 7, 7, 3, 3, 7, 3, 1, 1, 1, 72, 32, 32, 32,
            32, 32, 14, 14, 1, 1, 1, 2, 2,
        ]
        .map(|value| Some(value as u128))
    );

    let (found, values) = parameter_values(
        f_only,
        &[
            "int'($clog2(f()))",
            "4'($clog2(f()))",
            "int'($clog2(2 + f()))",
            "int'(1 + $clog2(f()))",
            "1 ? int'($clog2(f())) : 0",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(int_const(3)),
            Some(constant(3, 4, true)),
            Some(int_const(4)),
            Some(int_const(4)),
            Some(int_const(3)),
        ]
    );

    // The width expression of a size cast runs for a query of its type too,
    // and each query reads the bounds the width declares (§20.7, §6.24.1).
    for (query, expected) in [
        ("$size", 7),
        ("$left", 6),
        ("$right", 0),
        ("$high", 6),
        ("$low", 0),
        ("$increment", 1),
        ("$dimensions", 1),
        ("$unpacked_dimensions", 0),
        ("$bits", 7),
    ] {
        for expression in [
            format!("int'({query}(f()'(3)))"),
            format!("8'({query}(f()'(3)))"),
            format!("signed'({query}(f()'(3)))"),
        ] {
            let (found, values) = parameter_values(f_only, &[&expression]);
            assert!(
                found.diagnostics.is_empty(),
                "{expression}: {}",
                found.render()
            );
            assert_eq!(ints(&values), [Some(expected as u128)], "{expression}");
        }
    }

    // A call a known condition leaves is typed and not run: the arm gives
    // the value the condition selects, the call's return type its queries,
    // and nothing is reported.
    let (found, values) = parameter_values(
        f_only,
        &[
            "0 ? f() : 5",
            "0 ? (1 ? f() : 0) : 5",
            "0 ? f() + 1 : 5",
            "0 && f()",
            "1 || f()",
            "0 -> f()",
            "1 + (0 && f())",
            "0 && {f()}",
            "0 && $rtoi(f())",
            "0 ? $bits(f()) : 5",
            "0 ? int'($clog2(f())) : 5",
            "int'(0 ? f() : (2 inside {2}))",
            "$signed(1 ? (2 inside {2}) : f())",
            "1 ? 4 : $clog2(f())",
            "$clog2(1 ? 4 : f())",
            "$size(f())",
            "$left(f())",
            "$right(f())",
            "$high(f())",
            "$low(f())",
            "$increment(f())",
            "$dimensions(f())",
            "$unpacked_dimensions(f())",
            "1 ? $size(f()) : 5",
            "0 ? $size(f()) : 5",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        ints(&values),
        [
            // `$increment` of an `int`, a dimension `[31:0]`, is 1 as `[11:4]`'s is.
            5, 5, 5, 0, 1, 1, 1, 0, 0, 5, 5, 1, 1, 4, 2, 32, 31, 0, 31, 0, 1, 1, 0, 32, 5,
        ]
        .map(Some)
    );
}

#[test]
fn queries_read_a_constant_function_inside_them() {
    // A call of a constant function is read inside `$clog2` and `$bits`
    // (IEEE 1800-2017 §20.6, §13.4; #523).
    let (found, values) = parameter_values(
        "function automatic int f(); return 8; endfunction\n",
        &["f()", "$clog2(f())", "$bits(f())"],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [Some(int_const(8)), Some(int_const(3)), Some(int_const(32)),]
    );
}

#[test]
fn bit_queries_read_the_declared_bounds_of_a_parameter() {
    // A bit-vector query, `$bits`, `$clog2` and the array query functions
    // read a parameter's value and the declared bounds of its type (IEEE
    // 1800-2017 §20.6 to §20.9; #523).
    let (found, values) = parameter_values(
        "localparam [3:0] P = 7;\n",
        &[
            "7",
            "1_6'hABCD",
            "8'h0 | '1",
            "$countones(7)",
            "$countbits(7,1)",
            "$onehot(2)",
            "$onehot0(0)",
            "$isunknown(1'bx)",
            "$countones(P)",
            "$countones(P[2:1])",
            "$bits(P)",
            "$size(P)",
            "$left(P)",
            "$size(P[2:1])",
            "$left(P[2:1])",
            "$clog2(P + 1)",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(int_const(7)),
            Some(constant(0xABCD, 16, false)),
            Some(constant(255, 8, false)),
            Some(int_const(3)),
            Some(int_const(3)),
            Some(constant(1, 1, false)),
            Some(constant(1, 1, false)),
            Some(constant(1, 1, false)),
            Some(int_const(3)),
            Some(int_const(2)),
            Some(int_const(4)),
            Some(int_const(4)),
            Some(int_const(3)),
            Some(int_const(2)),
            Some(int_const(1)),
            Some(int_const(3)),
        ]
    );

    // A string literal is the packed constant of its characters where an
    // integral value is read (§5.9).
    let (found, values) = parameter_values_typed("", &["\"AB\""], "[15:0]");
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(values, [Some(constant(0x4142, 16, false))]);

    // A hierarchical name is an error of the design at the name, in a query
    // as elsewhere (IEEE 1800-2017 §6.20.2, §11.2.1).
    let (found, values) =
        parameter_values("localparam [3:0] P = 7;\n", &["$countbits(P, leaf.L[0])"]);
    assert_eq!(values, [None]);
    let errors = errors_of(&found);
    assert_eq!(errors.len(), 1, "{}", found.render());
    assert!(
        has(
            &errors,
            "`leaf.L[0]` is a hierarchical name: a constant expression reads none (IEEE 1800-2017 §6.20.2, §11.2.1)"
        ),
        "{}",
        found.render()
    );
}

#[test]
fn a_cast_under_a_logical_operator_reads_the_constant_function() {
    // A cast or a signing function under a logical operator reads the call
    // of a constant function it holds, and the operator gives one bit (IEEE
    // 1800-2017 §11.4.7, §6.24, §11.7).
    let (found, values) = parameter_values(
        "function automatic int f(); return 7; endfunction\n",
        &[
            "int'(f())",
            "-int'(f())",
            "1 && int'(f())",
            "0 || int'(f())",
            "0 && int'(f())",
            "1 && $signed(f())",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(int_const(7)),
            Some(int_const(-7)),
            Some(constant(1, 1, false)),
            Some(constant(1, 1, false)),
            Some(constant(0, 1, false)),
            Some(constant(1, 1, false)),
        ]
    );
}

#[test]
fn a_query_a_cast_and_a_conversion_read_their_operand_inside_operators() {
    // An operand read by the typing layer gives its value on its own and
    // under a unary or a binary operator: `$bits` of a net's type, a cast
    // and a signing function of a two-state parameter, a conversion of a
    // real parameter, a mathematical function, a concatenation and a
    // replication with a select after it (IEEE 1800-2017 §20.6, §6.24,
    // §11.7, §20.4, §20.8, §11.4.12, §11.5.1).
    let (found, values) = parameter_values(
        "logic [7:0] signal; localparam real R = 4.0; localparam bit [7:0] B = 8;\n",
        &[
            "$bits(signal)",
            "-$bits(signal)",
            "1 + $bits(signal)",
            "$bits(signal) * 2",
            "0 ? 1 : $bits(signal)",
            "int'(B)",
            "-int'(B)",
            "$signed(B)",
            "1 + $unsigned(B)",
            "$rtoi(R)",
            "-$rtoi(R)",
            "1 + $rtoi(R)",
            "$sqrt(R)",
            "-$sqrt(R)",
            "{B,8'h01}",
            "1 + {B,8'h01}",
            "1 + {2{B}}[7:0]",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(int_const(8)),
            Some(int_const(-8)),
            Some(int_const(9)),
            Some(int_const(16)),
            Some(int_const(8)),
            Some(int_const(8)),
            Some(int_const(-8)),
            Some(constant(8, 8, true)),
            Some(constant(9, 32, false)),
            Some(int_const(4)),
            Some(int_const(-4)),
            Some(int_const(5)),
            Some(Const::Real(2.0)),
            Some(Const::Real(-2.0)),
            Some(constant(2049, 16, false)),
            Some(constant(2050, 32, false)),
            Some(constant(9, 32, false)),
        ]
    );
}

/// The arms of a conditional under an operator take the width and the
/// signedness the operator gives them (IEEE 1800-2017 §11.8.2, Table 11-21).
#[test]
fn a_conditional_inside_an_operator_takes_the_operands_context() {
    let (found, values) = parameter_values(
        "localparam signed [3:0] P = 7, Q = 15;\n",
        &[
            "1 ? P : 4'sd0",
            "-(1 ? P : 4'sd0)",
            "16'sd1 + (1 ? P : 4'sd0)",
            "16'sd1 + (1 ? P + 4'sd1 : 4'sd0)",
            "16'd1 + (1 ? Q + 4'sd1 : 4'sd0)",
            "16'sd1 + (1 ? Q + 4'sd1 : 4'sd0)",
            "16'd1 + -(1 ? Q : 4'sd0)",
            "1 && (1 ? P : 4'sd0)",
            "0 || (1 ? P : 4'sd0)",
            "0 && (1 ? P : 4'sd0)",
            "1 || (1 ? P : 4'sd0)",
            "0 -> (1 ? P : 4'sd0)",
        ],
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        values,
        [
            Some(constant(7, 4, true)),
            Some(constant(9, 4, true)),
            Some(constant(8, 16, true)),
            Some(constant(9, 16, true)),
            Some(constant(17, 16, false)),
            Some(constant(1, 16, true)),
            Some(constant(65522, 16, false)),
            Some(constant(1, 1, false)),
            Some(constant(1, 1, false)),
            Some(constant(0, 1, false)),
            Some(constant(1, 1, false)),
            Some(constant(1, 1, false)),
        ]
    );
}

#[test]
fn standalone_evaluator_reads_the_declared_return_type_of_a_caller_function() {
    // The bounds and dimensions the array query functions read of a call
    // come from the declared return type of the constant function, which
    // needs no value of it (IEEE 1800-2017 §20.7, §20.8; #523).
    for (written, cases) in [
        (
            "logic [0:7]",
            vec![
                ("$left(f())", 0u128),
                ("$right(f())", 7),
                ("$increment(f())", u128::from(u32::MAX)),
                ("$bits(f())", 8),
            ],
        ),
        (
            "logic [2:3][7:4]",
            vec![
                ("$dimensions(f())", 2),
                ("$size(f(), 1)", 2),
                ("$size(f(), 2)", 4),
                ("$left(f(), 2)", 7),
                ("$bits(f())", 8),
            ],
        ),
    ] {
        let declarations = format!("function automatic {written} f(); return 0; endfunction\n");
        let (found, values) = parameter_values(
            &declarations,
            &cases
                .iter()
                .map(|(expression, _)| *expression)
                .collect::<Vec<_>>(),
        );
        assert!(
            found.diagnostics.is_empty(),
            "{written}: {}",
            found.render()
        );
        assert_eq!(
            ints(&values),
            cases
                .iter()
                .map(|(_, expected)| Some(*expected))
                .collect::<Vec<_>>(),
            "{written}"
        );
    }
}

/// Each written escape in a string literal inside a query is reported once,
/// for all ten functions of the family and in a nested query, in an arm a
/// known condition selects and in one it leaves (IEEE 1364-2005 §2.6.1; IEEE
/// 1800-2017 §5.9.2).
#[test]
fn each_undefined_escape_inside_a_query_is_reported_once() {
    for (expression, escapes) in [
        (r#"$bits("\q")"#, 1),
        (r#"$clog2("\q")"#, 1),
        (r#"$size("\q")"#, 1),
        (r#"$left("\q")"#, 1),
        (r#"$right("\q")"#, 1),
        (r#"$high("\q")"#, 1),
        (r#"$low("\q")"#, 1),
        (r#"$increment("\q")"#, 1),
        (r#"$dimensions("\q")"#, 1),
        (r#"$unpacked_dimensions("\q")"#, 1),
        (r#"$clog2($bits("\q"))"#, 1),
        (r#"$size("\q\q")"#, 2),
        (r#"1 ? $bits("\q") : 0"#, 1),
        (r#"0 ? $bits("\q") : 0"#, 1),
    ] {
        let (found, _) = parameter_values("", &[expression]);
        let reported: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::Literal)
            .collect();
        assert_eq!(reported.len(), escapes, "{expression}: {}", found.render());
        assert!(
            reported
                .iter()
                .all(|diagnostic| diagnostic.message == "unknown escape sequence `\\q`"),
            "{expression}: {}",
            found.render()
        );
    }
}

/// Each undefined escape of a string literal in a cast is reported once at
/// its own `\`, for the signedness function and the size cast that read it
/// (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9.2, §11.7, §6.24).
#[test]
fn casts_report_each_undefined_escape_at_its_source() {
    for (expression, width, signed) in [
        (r#"8'("\q")"#, 8, false),
        (r#"$signed("\q")"#, 8, true),
        (r#"16'($unsigned("\q\q"))"#, 16, false),
    ] {
        let (found, values) = parameter_values("", &[expression]);
        assert_eq!(
            values,
            [Some(constant(
                if expression.contains("\\q\\q") {
                    0x7171
                } else {
                    113
                },
                width,
                signed
            ))],
            "{expression}"
        );
        let escapes: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::Literal)
            .collect();
        let occurrences = expression.matches("\\q").count();
        assert_eq!(
            escapes.len(),
            occurrences,
            "{expression}: {}",
            found.render()
        );
        // Each report names the `\` of one occurrence, to the end of the
        // literal, and each occurrence once.
        let mut starts: Vec<_> = escapes
            .iter()
            .map(|diagnostic| {
                assert_eq!(diagnostic.message, "unknown escape sequence `\\q`");
                let loc = diagnostic.loc.unwrap();
                assert!(
                    found
                        .design
                        .sources()
                        .text(loc)
                        .is_some_and(|text| text.starts_with("\\q")),
                    "{}",
                    found.render()
                );
                loc.start
            })
            .collect();
        starts.sort();
        starts.dedup();
        assert_eq!(
            starts.len(),
            occurrences,
            "{expression}: {}",
            found.render()
        );
        assert_eq!(
            found.diagnostics.len(),
            occurrences,
            "{expression}: {}",
            found.render()
        );
    }
}

/// A time literal keeps the scale of time of the module inside a query, and
/// an untaken arm's is typed and not read (IEEE 1800-2017 §5.8, §20.8,
/// §11.4.11): `1ns` is a thousand in a module of `1ps/1ps`.
#[test]
fn a_time_literal_keeps_the_scale_of_time_inside_a_query() {
    let expressions = [
        "$clog2(1ns)",
        "$clog2(1ns + 1ns)",
        "$clog2($clog2(1ns))",
        "1 ? $clog2(1ns) : 0",
        "0 ? $clog2(1ns) : 7",
        "$clog2(1ns ? 2ns : 4ns)",
        "$size(logic [$rtoi(1ns)-1:0])",
        "$size(int, $rtoi(1ps))",
    ];
    let mut source = String::from("`timescale 1ps/1ps\nmodule top;\n");
    for (index, expression) in expressions.iter().enumerate() {
        source.push_str(&format!("  localparam R{index} = {expression};\n"));
    }
    source.push_str("endmodule\n");
    let found = systemverilog(&source);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        (0..expressions.len())
            .map(|index| top_parameter(&found, &format!("R{index}")))
            .collect::<Vec<_>>(),
        [10, 11, 4, 10, 7, 11, 1000, 32].map(|value| Some(int_const(value))),
        "{}",
        found.render()
    );
}

/// `disable fork` and `wait fork` (IEEE 1800 clause 9) and the nonblocking
/// event trigger `->>` (IEEE 1800 §15.5.1) are held on the statement, where
/// each was reported as not elaborated yet. `disable fork` and `wait fork`
/// hold nothing else. `->>` holds its event and the delay or event control
/// written before it, lowered as the control of an assignment is, with the
/// expressions of the control among those of the statement; a `->` holds
/// its event alone. A `wait` whose statement is a `fork` block is a `wait`
/// on its condition still.
#[test]
fn disable_fork_wait_fork_and_nonblocking_triggers_are_held_as_written() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  event ev, ready;\n",
        "  logic clk, en, a, b;\n",
        "  int n;\n",
        "  initial begin : run\n",
        "    fork : jobs\n",
        "      begin #5 n = n + 1; end\n",
        "      begin #7 n = n + 10; end\n",
        "    join_none\n",
        "    #3 disable fork;\n",
        "    fork\n",
        "      begin #5 a = 1; end\n",
        "    join_none\n",
        "    wait fork;\n",
        "    ->> ev;\n",
        "    ->> #2 ev;\n",
        "    ->> @(posedge clk iff en) ready;\n",
        "    ->> repeat (2) @(posedge clk) ready;\n",
        "    -> ev;\n",
        "    wait (en) fork b = 1; b = 0; join\n",
        "    disable fork;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let (construct, body) = procedural(&found, "top", 0);
    assert_eq!(construct, Construct::Initial);
    assert_eq!(
        found.design.stmt_text(body),
        concat!(
            "begin : run ",
            "fork : jobs begin #5 n = n + 1; end begin #7 n = n + 10; end join_none ",
            "#3 disable fork; ",
            "fork begin #5 a = 1; end join_none ",
            "wait fork; ",
            "->> ev; ->> #2 ev; ->> @(posedge clk iff en) ready; ",
            "->> repeat (2) @(posedge clk) ready; -> ev; ",
            "wait (en) fork b = 1; b = 0; join ",
            "disable fork; ",
            "end"
        )
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    assert_eq!(stmts.len(), 11);
    let at = |index: usize| {
        found
            .design
            .position(stmt(&found, stmts[index]).loc)
            .expect("a position")
            .to_string()
    };
    assert_eq!(
        (0..11).map(at).collect::<Vec<_>>(),
        [
            "top.sv:6:5",
            "top.sv:10:5",
            "top.sv:11:5",
            "top.sv:14:5",
            "top.sv:15:5",
            "top.sv:16:5",
            "top.sv:17:5",
            "top.sv:18:5",
            "top.sv:19:5",
            "top.sv:20:5",
            "top.sv:21:5",
        ]
    );

    let StmtKind::Delay {
        delay,
        body: Some(disabled),
    } = &stmt(&found, stmts[1]).kind
    else {
        panic!("`#3 disable fork;` is a delay control over the statement");
    };
    assert_eq!(integer(&found, delay.values[0]).0, 32);
    assert!(matches!(
        stmt(&found, *disabled).kind,
        StmtKind::DisableFork
    ));
    assert_eq!(
        found
            .design
            .position(stmt(&found, *disabled).loc)
            .map(|position| position.to_string()),
        Some("top.sv:10:8".to_owned())
    );
    assert!(matches!(
        stmt(&found, stmts[10]).kind,
        StmtKind::DisableFork
    ));
    assert!(matches!(stmt(&found, stmts[3]).kind, StmtKind::WaitFork));
    for index in [3, 10] {
        assert!(stmt(&found, stmts[index]).children().is_empty());
        assert!(stmt(&found, stmts[index]).exprs().is_empty());
    }

    let StmtKind::Trigger {
        event,
        nonblocking,
        control,
    } = &stmt(&found, stmts[4]).kind
    else {
        panic!("`->> ev;` is a trigger");
    };
    assert!(refers(&found, *event) == "ev");
    assert!(*nonblocking);
    assert!(control.is_none());
    assert!(stmt(&found, stmts[4]).children().is_empty());
    assert_eq!(stmt(&found, stmts[4]).exprs(), [*event]);

    let StmtKind::Trigger {
        event,
        nonblocking: true,
        control: Some(iapyx::design::TimingControl::Delay(delay)),
    } = &stmt(&found, stmts[5]).kind
    else {
        panic!("`->> #2 ev;` is a trigger with a delay control");
    };
    assert!(refers(&found, *event) == "ev");
    assert_eq!(delay.values.len(), 1);
    assert_eq!(
        integer(&found, delay.values[0]),
        (32, "00000000000000000000000000000010".to_owned(), true)
    );
    assert_eq!(stmt(&found, stmts[5]).exprs(), [*event, delay.values[0]]);

    let StmtKind::Trigger {
        event: ready,
        nonblocking: true,
        control: Some(iapyx::design::TimingControl::Event(control)),
    } = &stmt(&found, stmts[6]).kind
    else {
        panic!("`->> @(posedge clk iff en) ready;` is a trigger with an event control");
    };
    assert!(refers(&found, *ready) == "ready");
    assert!(control.repeat.is_none());
    assert_eq!(control.items.len(), 1);
    assert_eq!(control.items[0].edge, Some(Edge::Posedge));
    assert!(refers(&found, control.items[0].expr) == "clk");
    let cond = control.items[0].cond.expect("the `iff` condition");
    assert!(refers(&found, cond) == "en");
    assert_eq!(
        stmt(&found, stmts[6]).exprs(),
        [*ready, control.items[0].expr, cond]
    );

    let StmtKind::Trigger {
        event: ready,
        nonblocking: true,
        control: Some(iapyx::design::TimingControl::Event(control)),
    } = &stmt(&found, stmts[7]).kind
    else {
        panic!("`->> repeat (2) @(posedge clk) ready;` is a trigger with a repeated control");
    };
    assert!(refers(&found, *ready) == "ready");
    let count = control.repeat.expect("the repeat count");
    assert_eq!(integer(&found, count).1, "00000000000000000000000000000010");
    assert_eq!(control.items.len(), 1);
    assert_eq!(control.items[0].edge, Some(Edge::Posedge));
    assert!(refers(&found, control.items[0].expr) == "clk");
    assert!(control.items[0].cond.is_none());
    assert_eq!(
        stmt(&found, stmts[7]).exprs(),
        [*ready, count, control.items[0].expr]
    );

    let StmtKind::Trigger {
        event,
        nonblocking: false,
        control: None,
    } = &stmt(&found, stmts[8]).kind
    else {
        panic!("`-> ev;` is a blocking trigger");
    };
    assert!(refers(&found, *event) == "ev");
    assert_eq!(stmt(&found, stmts[8]).exprs(), [*event]);

    let StmtKind::Wait {
        cond,
        body: Some(waited),
    } = &stmt(&found, stmts[9]).kind
    else {
        panic!("`wait (en) fork ... join` waits on its condition");
    };
    assert!(refers(&found, *cond) == "en");
    assert!(matches!(
        stmt(&found, *waited).kind,
        StmtKind::Parallel { .. }
    ));

    let objects = |id: StmtId| {
        let mut found_objects = Vec::new();
        references(&found, id, &mut found_objects);
        found_objects
            .iter()
            .map(|object| found.design.object_path(*object))
            .collect::<Vec<_>>()
    };
    assert_eq!(objects(stmts[6]), ["top.ready", "top.clk", "top.en"]);
    assert_eq!(objects(stmts[4]), ["top.ev"]);
}

/// `disable fork`, `wait fork` and `->>` are of IEEE 1800: read as
/// Verilog-2005, each is a syntax error of the parser, as IEEE 1364-2005
/// gives none of them. A `disable` of a named block, a `wait` on a
/// condition and a blocking trigger are statements of Verilog-2005 and are
/// lowered there as they are in IEEE 1800. What the references make of the
/// three read as 1364-2005 is in the differential test.
#[test]
fn disable_fork_wait_fork_and_a_nonblocking_trigger_require_systemverilog() {
    for statement in [
        "disable fork;",
        "wait fork;",
        "->> ev;",
        "->> #2 ev;",
        "->> @(posedge en) ev;",
    ] {
        let text = format!(
            "module top;\n  reg en;\n  event ev;\n  initial begin\n    {statement}\n  end\nendmodule\n"
        );
        let parsed = Language::Verilog2005.parse(&text);
        assert!(!parsed.is_ok(), "{statement} read as Verilog-2005");
        let rendered = parsed.render("top.v");
        assert!(
            rendered
                .lines()
                .next()
                .is_some_and(|line| line.contains("error")),
            "{statement} read as Verilog-2005 reports no error:\n{rendered}"
        );
    }
    let found = plain(concat!(
        "module top;\n",
        "  reg en, b;\n",
        "  event ev;\n",
        "  initial begin : run\n",
        "    fork b = 1; join\n",
        "    -> ev;\n",
        "    wait (en) fork b = 0; b = 1; join\n",
        "    disable run;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let (_, body) = procedural(&found, "top", 0);
    assert_eq!(
        found.design.stmt_text(body),
        "begin : run fork b = 1; join -> ev; wait (en) fork b = 0; b = 1; join disable run; end"
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    assert!(matches!(
        stmt(&found, stmts[1]).kind,
        StmtKind::Trigger {
            nonblocking: false,
            control: None,
            ..
        }
    ));
    assert!(matches!(stmt(&found, stmts[2]).kind, StmtKind::Wait { .. }));
}

/// In the body of a constant function, `disable fork`, `wait fork` and `->>`
/// are reported where they stand, as a `disable` of no block, a `wait` and
/// an event trigger are.
#[test]
fn a_constant_function_refuses_disable_fork_wait_fork_and_a_nonblocking_trigger() {
    for (statement, problem) in [
        (
            "disable fork;",
            "`disable` in a constant function must target an enclosing named block",
        ),
        ("wait fork;", "a wait in a constant function"),
        ("->> ev;", "an event trigger in a constant function"),
        ("->> #1 ev;", "an event trigger in a constant function"),
    ] {
        let text = format!(
            "module top;\n  event ev;\n  localparam P = f();\n  function f;\n    begin {statement} f = 1; end\n  endfunction\nendmodule\n"
        );
        let found = systemverilog(&text);
        assert!(found.has_errors(), "{statement}");
        assert!(
            problems(&found, Severity::Error)
                .iter()
                .any(|error| error.contains(problem)),
            "{statement}: {}",
            found.render()
        );
    }
}

/// `break` and `continue` (IEEE 1800 §12.8) are held on the statement as
/// statements of their own, `StmtKind::Break` and `StmtKind::Continue`,
/// where each was reported as not elaborated yet: each holds nothing else,
/// in a `for`, a `while`, a `do` loop, a `repeat` and a `forever`, in a
/// branch of an `if`, in a named block and as an item of a `case`. Whether
/// the kernel jumps out of the loop, or to the end of its statement and on
/// to its control, is for the kernel.
#[test]
fn break_and_continue_are_held_as_statements_of_their_loop() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int i, n;\n",
        "  initial begin : run\n",
        "    for (i = 0; i < 6; i = i + 1) begin\n",
        "      if (i == 2) continue;\n",
        "      if (i == 4) break;\n",
        "      n = n + 1;\n",
        "    end\n",
        "    while (i > 0) begin : counted\n",
        "      i = i - 1;\n",
        "      case (i) 2: continue; default: n = n + 1; endcase\n",
        "      if (n > 9) break;\n",
        "    end\n",
        "    do begin i = i + 1; if (i == 3) break; end while (i < 9);\n",
        "    repeat (3) begin if (i == 5) continue; n = n + 1; end\n",
        "    forever begin n = n + 1; if (n > 20) break; end\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let (construct, body) = procedural(&found, "top", 0);
    assert_eq!(construct, Construct::Initial);
    assert_eq!(
        found.design.stmt_text(body),
        concat!(
            "begin : run ",
            "for (i = 0; i < 6; i = i + 1) begin if (i == 2) continue; if (i == 4) break; n = n + 1; end ",
            "while (i > 0) begin : counted i = i - 1; ",
            "case (i) 2: continue; default: n = n + 1; endcase if (n > 9) break; end ",
            "do begin i = i + 1; if (i == 3) break; end while (i < 9); ",
            "repeat (3) begin if (i == 5) continue; n = n + 1; end ",
            "forever begin n = n + 1; if (n > 20) break; end ",
            "end"
        )
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let [r#for, counted, r#do, repeat, forever] = &stmts[..] else {
        panic!("five loops, found {stmts:?}");
    };
    let StmtKind::For { body: pass, .. } = &stmt(&found, *r#for).kind else {
        panic!("a `for` loop");
    };
    let StmtKind::Block { stmts, .. } = &stmt(&found, *pass).kind else {
        panic!("the body of the `for` loop");
    };
    let [skipped, ended, ..] = &stmts[..] else {
        panic!("three statements, found {stmts:?}");
    };
    let StmtKind::If { then: resumed, .. } = &stmt(&found, *skipped).kind else {
        panic!("the `if` that continues");
    };
    let StmtKind::If { then: left, .. } = &stmt(&found, *ended).kind else {
        panic!("the `if` that breaks");
    };
    assert!(matches!(stmt(&found, *resumed).kind, StmtKind::Continue));
    assert!(matches!(stmt(&found, *left).kind, StmtKind::Break));
    let position = |id: StmtId| {
        found
            .design
            .position(stmt(&found, id).loc)
            .map(|position| position.to_string())
    };
    assert_eq!(position(*resumed).as_deref(), Some("top.sv:5:19"));
    assert_eq!(position(*left).as_deref(), Some("top.sv:6:19"));
    assert_eq!(found.design.stmt_text(*resumed), "continue;");
    assert_eq!(found.design.stmt_text(*left), "break;");
    for jump in [*resumed, *left] {
        assert!(stmt(&found, jump).children().is_empty());
        assert!(stmt(&found, jump).exprs().is_empty());
    }

    let StmtKind::While { body: pass, .. } = &stmt(&found, *counted).kind else {
        panic!("a `while` loop");
    };
    let StmtKind::Block { stmts, .. } = &stmt(&found, *pass).kind else {
        panic!("the body of the `while` loop");
    };
    let [_, selected, ended, ..] = &stmts[..] else {
        panic!("three statements, found {stmts:?}");
    };
    let StmtKind::Case {
        arms,
        default: Some(default),
        ..
    } = &stmt(&found, *selected).kind
    else {
        panic!("the `case` statement");
    };
    let [resumed] = &arms[..] else {
        panic!("one arm beside the default, found {arms:?}");
    };
    assert!(matches!(
        stmt(&found, resumed.body.unwrap()).kind,
        StmtKind::Continue
    ));
    assert_eq!(
        position(resumed.body.unwrap()).as_deref(),
        Some("top.sv:11:19")
    );
    assert!(matches!(
        stmt(&found, *default).kind,
        StmtKind::Assign { .. }
    ));
    let StmtKind::If { then: left, .. } = &stmt(&found, *ended).kind else {
        panic!("the `if` that breaks");
    };
    assert!(matches!(stmt(&found, *left).kind, StmtKind::Break));
    assert_eq!(position(*left).as_deref(), Some("top.sv:12:18"));

    let StmtKind::DoWhile { body: pass, .. } = &stmt(&found, *r#do).kind else {
        panic!("a `do` loop");
    };
    let StmtKind::Block { stmts, .. } = &stmt(&found, *pass).kind else {
        panic!("the body of the `do` loop");
    };
    let StmtKind::If { then: left, .. } = &stmt(&found, stmts[1]).kind else {
        panic!("the `if` that breaks");
    };
    assert!(matches!(stmt(&found, *left).kind, StmtKind::Break));

    let StmtKind::Repeat { body: pass, .. } = &stmt(&found, *repeat).kind else {
        panic!("a `repeat` loop");
    };
    let StmtKind::Block { stmts, .. } = &stmt(&found, *pass).kind else {
        panic!("the body of the `repeat` loop");
    };
    let StmtKind::If { then: resumed, .. } = &stmt(&found, stmts[0]).kind else {
        panic!("the `if` that continues");
    };
    assert!(matches!(stmt(&found, *resumed).kind, StmtKind::Continue));

    let StmtKind::Forever { body: pass } = &stmt(&found, *forever).kind else {
        panic!("a `forever` loop");
    };
    let StmtKind::Block { stmts, .. } = &stmt(&found, *pass).kind else {
        panic!("the body of the `forever` loop");
    };
    let StmtKind::If { then: left, .. } = &stmt(&found, stmts[1]).kind else {
        panic!("the `if` that breaks");
    };
    assert!(matches!(stmt(&found, *left).kind, StmtKind::Break));
}

/// A `break` and a `continue` can only be used in a loop, and neither can
/// be used inside a fork-join block to control a loop outside the block
/// (IEEE 1800 §12.8). Each is an error at the keyword where it stands so,
/// with code `jump`, and the statement is held as it is written. A loop
/// inside the fork-join block is controlled from inside the block.
#[test]
fn a_break_or_a_continue_outside_a_loop_is_an_error_where_it_stands() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int n;\n",
        "  initial begin\n",
        "    break;\n",
        "    continue;\n",
        "  end\n",
        "  initial begin\n",
        "    fork break; join\n",
        "  end\n",
        "  initial begin\n",
        "    for (int i = 0; i < 3; i++) begin\n",
        "      fork\n",
        "        break;\n",
        "        begin continue; end\n",
        "        fork break; join\n",
        "        for (int j = 0; j < 2; j++) break;\n",
        "        while (n) begin continue; end\n",
        "      join\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:4:5: `break` can only be used in a loop (IEEE 1800 §12.8)",
            "top.sv:5:5: `continue` can only be used in a loop (IEEE 1800 §12.8)",
            "top.sv:8:10: `break` can only be used in a loop (IEEE 1800 §12.8)",
            "top.sv:13:9: `break` cannot be used inside a fork-join block to control a loop outside the block (IEEE 1800 §12.8)",
            "top.sv:14:15: `continue` cannot be used inside a fork-join block to control a loop outside the block (IEEE 1800 §12.8)",
            "top.sv:15:14: `break` cannot be used inside a fork-join block to control a loop outside the block (IEEE 1800 §12.8)",
        ],
        "{}",
        found.render()
    );
    assert!(found.has_errors());
    assert!(
        found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .all(|diagnostic| diagnostic.code == Code::Jump),
        "{}",
        found.render()
    );
    // No construct is left unread: the two statements inside the loop of
    // the block are held, and so is each statement reported.
    assert!(found.design.is_complete());
    let (_, body) = procedural(&found, "top", 2);
    assert_eq!(
        found.design.stmt_text(body),
        concat!(
            "begin for (i = 0; i < 3; i = i + 1) ",
            "begin fork break; begin continue; end fork break; join ",
            "for (j = 0; j < 2; j = j + 1) break; ",
            "while (n) begin continue; end join end end"
        )
    );
}

/// `break` and `continue` are of IEEE 1800 (§12.8): read as Verilog-2005,
/// each is an identifier, and `break;` and `continue;` are calls of tasks
/// nothing declares, reported as a call of a task is. What the references
/// make of the two read as 1364-2005 is in the differential test.
#[test]
fn a_break_and_a_continue_read_as_verilog_2005_are_calls_of_a_task() {
    let found = plain(concat!(
        "module top;\n",
        "  integer i;\n",
        "  initial begin\n",
        "    for (i = 0; i < 3; i = i + 1) begin\n",
        "      break;\n",
        "      continue;\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
    ));
    let errors = problems(&found, Severity::Error);
    assert_eq!(
        errors,
        [
            "top.v:5:7: a call of a task (IEEE 1364-2005 clause 10; IEEE 1800 clause 13) is not elaborated yet".to_owned(),
            "top.v:6:7: a call of a task (IEEE 1364-2005 clause 10; IEEE 1800 clause 13) is not elaborated yet".to_owned(),
        ],
        "{}",
        found.render()
    );
    assert!(!found.design.is_complete());
}

/// The loop variables of a `foreach` held in the design, one entry for each
/// slot of its header: the path of the variable and the dimension it
/// iterates, or `-` for an empty slot.
fn loop_variables(found: &Elaborated, id: StmtId) -> Vec<String> {
    let StmtKind::Foreach { vars, .. } = &stmt(found, id).kind else {
        panic!("`{}` is no `foreach`", found.design.stmt_text(id));
    };
    vars.iter()
        .map(|var| match var {
            Some(var) => format!("{} {}", found.design.object_path(var.var), var.dim),
            None => "-".to_owned(),
        })
        .collect()
}

/// A `foreach` (IEEE 1800 §12.7.3) is held on the statement with the array
/// it names, its loop variables and its statement, where it was reported
/// as not elaborated yet. Each loop variable is an `int` of the scope
/// without a name the loop opens, with the dimension of the array at its
/// position: the unpacked dimensions, then the packed ones, each from its
/// left bound to its right bound, and the implicit range of an integer atom
/// type. An empty slot skips its dimension, a dimension after the last
/// slot is not iterated, and a header that names no loop variable holds
/// none. A loop variable hides the name around it, the one of the module
/// and the one of the loop outside.
#[test]
fn a_foreach_holds_its_array_its_loop_variables_and_their_dimensions() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int A [2][3];\n",
        "  bit [3:0][2:1] B [5:1][4];\n",
        "  logic [7:4] v;\n",
        "  int up [1:3];\n",
        "  int n;\n",
        "  wire [3:0] w [1:2];\n",
        "  int i;\n",
        "  initial begin : run\n",
        "    foreach (A[i, j]) n = n + i * j;\n",
        "    foreach (B[q, r, , s]) n = n + q + r + s;\n",
        "    foreach (v[k]) n = n + k;\n",
        "    foreach (up[k]) n = n + k;\n",
        "    foreach (B[q]) n = n + q;\n",
        "    foreach (B[, r]) n = n + r;\n",
        "    foreach (A[]) n = n + 1;\n",
        "    foreach (n[b]) n = n + b;\n",
        "    foreach (w[a, b]) n = n + a + b;\n",
        "    foreach (A[i]) foreach (A[i]) n = n + i;\n",
        "    n = i;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let (construct, body) = procedural(&found, "top", 0);
    assert_eq!(construct, Construct::Initial);
    assert_eq!(
        found.design.stmt_text(body),
        concat!(
            "begin : run ",
            "foreach (A[i, j]) n = n + i * j; ",
            "foreach (B[q, r, , s]) n = n + q + r + s; ",
            "foreach (v[k]) n = n + k; ",
            "foreach (up[k]) n = n + k; ",
            "foreach (B[q]) n = n + q; ",
            "foreach (B[, r]) n = n + r; ",
            "foreach (A[]) n = n + 1; ",
            "foreach (n[b]) n = n + b; ",
            "foreach (w[a, b]) n = n + a + b; ",
            "foreach (A[i]) foreach (A[i]) n = n + i; ",
            "n = i; ",
            "end"
        )
    );
    let StmtKind::Block { stmts, .. } = &stmt(&found, body).kind else {
        panic!("a sequential block");
    };
    let [two, skipped, packed, ascending, outer, second, none, atom, net, nested, after] =
        &stmts[..]
    else {
        panic!("eleven statements, found {stmts:?}");
    };
    for (id, expected) in [
        (
            two,
            &["top.run.unnamedblk1.i [0:1]", "top.run.unnamedblk1.j [0:2]"][..],
        ),
        (
            skipped,
            &[
                "top.run.unnamedblk2.q [5:1]",
                "top.run.unnamedblk2.r [0:3]",
                "-",
                "top.run.unnamedblk2.s [2:1]",
            ][..],
        ),
        (packed, &["top.run.unnamedblk3.k [7:4]"][..]),
        (ascending, &["top.run.unnamedblk4.k [1:3]"][..]),
        (outer, &["top.run.unnamedblk5.q [5:1]"][..]),
        (second, &["-", "top.run.unnamedblk6.r [0:3]"][..]),
        (none, &[][..]),
        (atom, &["top.run.unnamedblk8.b [31:0]"][..]),
        (
            net,
            &["top.run.unnamedblk9.a [1:2]", "top.run.unnamedblk9.b [3:0]"][..],
        ),
        (nested, &["top.run.unnamedblk10.i [0:1]"][..]),
    ] {
        assert_eq!(
            loop_variables(&found, *id),
            expected,
            "{}",
            found.design.stmt_text(*id)
        );
    }
    // The statement holds its array and its body, and nothing else.
    let StmtKind::Foreach { array, vars, body } = &stmt(&found, *two).kind else {
        panic!("a `foreach`");
    };
    assert_eq!(refers(&found, *array), "A");
    assert_eq!(stmt(&found, *two).exprs(), [*array]);
    assert_eq!(stmt(&found, *two).children(), [*body]);
    assert_eq!(
        found
            .design
            .position(stmt(&found, *two).loc)
            .map(|position| position.to_string())
            .as_deref(),
        Some("top.sv:10:5")
    );
    // A loop variable is an `int` variable of the scope the loop opens,
    // declared where its name stands in the header.
    let first = vars[0].expect("the loop variable `i`");
    let declared = found.design.object(first.var);
    assert_eq!(declared.kind, ObjKind::Var);
    assert_eq!(found.design.r#type(declared.ty).name(), "int");
    assert_eq!(first.dim, Dim::new(0, 1));
    assert_eq!(
        found
            .design
            .position(declared.loc)
            .map(|position| position.to_string())
            .as_deref(),
        Some("top.sv:10:16")
    );
    let scope = found.design.scope(declared.scope);
    assert!(scope.name.is_empty());
    let Some(Found::Scope(run)) = found.design.find("top.run") else {
        panic!("no scope `top.run`");
    };
    assert_eq!(scope.parent, Some(run));
    assert_eq!(object(&found, "top.run.unnamedblk1.i"), first.var);
    // The `i` the statement of the inner loop reads is the inner loop's,
    // which hides the outer loop's, which hides the module's; after the
    // loops the name is the module's again.
    let module = object(&found, "top.i");
    let StmtKind::Foreach {
        vars: outer_vars,
        body: inner,
        ..
    } = &stmt(&found, *nested).kind
    else {
        panic!("the outer loop");
    };
    let StmtKind::Foreach {
        vars: inner_vars,
        body: reads,
        ..
    } = &stmt(&found, *inner).kind
    else {
        panic!("the inner loop");
    };
    let (outer_i, inner_i) = (outer_vars[0].unwrap().var, inner_vars[0].unwrap().var);
    assert_eq!(found.design.object_path(inner_i), "top.run.unnamedblk11.i");
    let mut read = Vec::new();
    for id in stmt(&found, *reads).exprs() {
        expression(&found, id, &mut read);
    }
    assert!(read.contains(&inner_i), "{read:?}");
    assert!(!read.contains(&outer_i) && !read.contains(&module));
    let mut read = Vec::new();
    for id in stmt(&found, *after).exprs() {
        expression(&found, id, &mut read);
    }
    assert!(read.contains(&module), "{read:?}");
}

/// The dimensions of a `foreach` are read in each instance, with the
/// parameters of that instance, and the array may be an unpacked array
/// parameter (IEEE 1800 §12.7.3).
#[test]
fn a_foreach_reads_its_dimensions_in_each_instance() {
    let found = systemverilog(concat!(
        "module child #(parameter W = 2, parameter D = 1) ();\n",
        "  logic [W-1:0] m [D:0];\n",
        "  parameter int P [W] = '{default: 1};\n",
        "  int n;\n",
        "  initial foreach (m[i, j]) n = n + 1;\n",
        "  initial foreach (P[k]) n = n + P[k];\n",
        "endmodule\n",
        "module top;\n",
        "  child u0 ();\n",
        "  child #(.W(4), .D(2)) u1 ();\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    for (instance, memory, parameter) in [
        (
            "top.u0",
            ["top.u0.unnamedblk1.i [1:0]", "top.u0.unnamedblk1.j [1:0]"],
            "top.u0.unnamedblk2.k [0:1]",
        ),
        (
            "top.u1",
            ["top.u1.unnamedblk1.i [2:0]", "top.u1.unnamedblk1.j [3:0]"],
            "top.u1.unnamedblk2.k [0:3]",
        ),
    ] {
        let (_, body) = procedural(&found, instance, 0);
        assert_eq!(loop_variables(&found, body), memory, "{instance}");
        let (_, body) = procedural(&found, instance, 1);
        assert_eq!(loop_variables(&found, body), [parameter], "{instance}");
    }
}

/// What the header of a `foreach` may not write (IEEE 1800 §12.7.3): no
/// more loop variables than the array has dimensions, counted by position,
/// and no loop variable with the name of the array; a loop variable is
/// read-only in the statement, to an assignment, an increment and a
/// `force` alike. Each is an error where it stands, with the code `loop`
/// for the header and `assignment` for a write, and a loop
/// variable named twice is a name declared twice in the scope of the loop.
/// The statement is held, so no construct is left unread.
#[test]
fn a_foreach_header_error_is_reported_where_it_stands() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int A [2];\n",
        "  logic L [2];\n",
        "  logic s;\n",
        "  real r;\n",
        "  event e;\n",
        "  int n;\n",
        "  initial begin\n",
        "    foreach (L[i, j]) n = n + 1;\n",
        "    foreach (s[i]) n = n + 1;\n",
        "    foreach (r[i]) n = n + 1;\n",
        "    foreach (e[i]) n = n + 1;\n",
        "    foreach (A[A]) n = n + 1;\n",
        "    foreach (A[i, i]) n = n + 1;\n",
        "    foreach (A[i]) i = 0;\n",
        "    foreach (A[i]) i++;\n",
        "    foreach (A[i]) begin A[i] = i; n += i; end\n",
        "    foreach (L[i, , k]) n = n + k;\n",
        "    foreach (L[i, ]) n = n + 1;\n",
        "    foreach (r[]) n = n + 1;\n",
        "    foreach (A[i]) force i = 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    let rule = "a `foreach` names no more loop variables than its array has dimensions \
                (IEEE 1800 §12.7.3)";
    assert_eq!(
        problems(&found, Severity::Error),
        [
            format!("top.sv:9:19: `j` is the loop variable of dimension 2 and `L` has 1 dimension: {rule}"),
            format!("top.sv:10:16: `i` is the loop variable of dimension 1 and `s` has none: {rule}"),
            format!("top.sv:11:16: `i` is the loop variable of dimension 1 and `r` has none: {rule}"),
            format!("top.sv:12:16: `i` is the loop variable of dimension 1 and `e` has none: {rule}"),
            "top.sv:13:16: `A` is a loop variable with the name of the array of its `foreach` (IEEE 1800 §12.7.3)".to_owned(),
            "top.sv:14:19: `i` is declared twice in one scope".to_owned(),
            "top.sv:15:20: `i` is a loop variable of a `foreach` and cannot be written".to_owned(),
            "top.sv:16:20: `i` is a loop variable of a `foreach` and cannot be written".to_owned(),
            format!("top.sv:18:21: `k` is the loop variable of dimension 3 and `L` has 1 dimension: {rule}"),
            "top.sv:21:26: `i` is a loop variable of a `foreach` and cannot be written".to_owned(),
        ],
        "{}",
        found.render()
    );
    let codes: Vec<Code> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| diagnostic.code)
        .collect();
    assert_eq!(
        codes,
        [
            Code::Loop,
            Code::Loop,
            Code::Loop,
            Code::Loop,
            Code::Loop,
            Code::Duplicate,
            Code::Assignment,
            Code::Assignment,
            Code::Loop,
            Code::Assignment,
        ]
    );
    assert!(found.has_errors());
    assert!(found.design.is_complete());
    // An element of the array is written with a loop variable as its index.
    // A comma after the last loop variable opens no slot, where the slot of
    // a loop variable that is an error is held empty.
    let (_, body) = procedural(&found, "top", 0);
    let text = found.design.stmt_text(body);
    assert!(
        text.contains("foreach (A[i]) begin A[i] = i; n = n + i; end"),
        "{text}"
    );
    assert!(text.contains("foreach (L[i]) n = n + 1;"), "{text}");
    assert!(
        text.starts_with("begin foreach (L[i, ]) n = n + 1;"),
        "{text}"
    );
}

/// The forms of a `foreach` elaboration does not read are reported where
/// they stand, and the design is not complete: a select of an array as the
/// array, which Verilator 5.054 reads and Icarus Verilog 13.0 refuses with
/// a syntax error, an array through a hierarchy, and a loop variable over
/// the characters of a string. A `foreach` over an array whose declaration
/// was reported, a queue, a dynamic or an associative array, is left unread
/// with it, and an array nothing declares is an error at its name.
#[test]
fn a_foreach_elaboration_does_not_read_is_reported_where_it_stands() {
    let found = systemverilog(concat!(
        "module child; int a [3]; endmodule\n",
        "module top;\n",
        "  child u ();\n",
        "  int m [2][3];\n",
        "  int q [$];\n",
        "  int d [];\n",
        "  int aa [string];\n",
        "  string str;\n",
        "  string names [2];\n",
        "  int n;\n",
        "  initial begin\n",
        "    foreach (m[1][j]) n = n + j;\n",
        "    foreach (u.a[j]) n = n + j;\n",
        "    foreach (q[j]) n = n + j;\n",
        "    foreach (d[j]) n = n + j;\n",
        "    foreach (aa[j]) n = n + 1;\n",
        "    foreach (str[j]) n = n + j;\n",
        "    foreach (names[x, y]) n = n + x;\n",
        "    foreach (names[x]) n = n + x;\n",
        "    foreach (nothing[j]) n = n + j;\n",
        "  end\n",
        "endmodule\n",
    ));
    let statements = "(IEEE 1800 §9.4.2, clause 12, clause 14, clause 15, clause 16, clause 18) \
                      is not elaborated yet";
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.sv:5:9: a queue (IEEE 1800 §6.7) is not elaborated yet".to_owned(),
            "top.sv:6:9: a dynamic array (IEEE 1800 §6.7) is not elaborated yet".to_owned(),
            "top.sv:7:10: an associative array (IEEE 1800 §6.7) is not elaborated yet".to_owned(),
            format!("top.sv:12:14: a `foreach` over a select of an array {statements}"),
            "top.sv:13:14: a hierarchical reference (IEEE 1364-2005 §12.5; IEEE 1800 clause 23) is not elaborated yet".to_owned(),
            format!("top.sv:17:18: a `foreach` over the characters of a string {statements}"),
            format!("top.sv:18:23: a `foreach` over the characters of a string {statements}"),
            "top.sv:20:14: nothing declares `nothing`".to_owned(),
        ],
        "{}",
        found.render()
    );
    assert!(!found.design.is_complete());
    let (_, body) = procedural(&found, "top", 0);
    assert_eq!(
        found.design.stmt_text(body),
        concat!(
            "begin <unsupported>; <unsupported>; <unsupported>; <unsupported>; <unsupported>; ",
            "<unsupported>; <unsupported>; foreach (names[x]) n = n + x; <unsupported>; end"
        )
    );
}

/// A `foreach` is a loop (IEEE 1800 §12.8): a `break` and a `continue` in
/// its statement control it, and neither may control it from inside a
/// fork-join block. The scope it opens has no name, so a named block of its
/// statement is named through the scope around the loop, and the second of
/// two blocks of one name through the `unnamedblk<n>` segment of its loop,
/// as for the scope of a `for` header that declares. A block of the
/// statement is a block a `disable` finds.
#[test]
fn a_foreach_is_a_loop_and_opens_a_scope_without_a_name() {
    let found = systemverilog(concat!(
        "module top;\n",
        "  int A [5];\n",
        "  int n;\n",
        "  initial begin\n",
        "    foreach (A[i]) begin : b\n",
        "      if (i == 1) continue;\n",
        "      if (i == 3) break;\n",
        "      if (i == 4) disable b;\n",
        "      n = n + i;\n",
        "    end\n",
        "    foreach (A[i]) begin : b int x; x = i; end\n",
        "    foreach (A[i]) begin : c n = n + i; end\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let (_, body) = procedural(&found, "top", 0);
    assert_eq!(
        found.design.stmt_text(body),
        concat!(
            "begin ",
            "foreach (A[i]) begin : b if (i == 1) continue; if (i == 3) break; ",
            "if (i == 4) disable b; n = n + i; end ",
            "foreach (A[i]) begin : b x = i; end ",
            "foreach (A[i]) begin : c n = n + i; end ",
            "end"
        )
    );
    let mut blocks: Vec<String> = ["top.b", "top.unnamedblk2.b", "top.c"]
        .into_iter()
        .filter_map(|path| match found.design.find(path) {
            Some(Found::Scope(scope)) => Some(found.design.scope_path(scope)),
            _ => None,
        })
        .collect();
    blocks.sort();
    assert_eq!(blocks, ["top.b", "top.c", "top.unnamedblk2.b"]);
    assert!(found.design.find("top.unnamedblk2.b.x").is_some());
    // The loop variable of each loop is found through the segment of its
    // loop, numbered as the loops are written.
    for path in [
        "top.unnamedblk1.i",
        "top.unnamedblk2.i",
        "top.unnamedblk3.i",
    ] {
        let Some(Found::Object(variable)) = found.design.find(path) else {
            panic!("`{path}` is no loop variable");
        };
        assert_eq!(found.design.object_path(variable), path);
    }

    // A statement label before the loop is read as a block around the
    // loop, as one before a `for` is: a block of the statement is found
    // through the label, and the loop variable through the segment of the
    // loop inside it, where IEEE 1800 §12.7.3 has the label name the block
    // of the loop itself.
    let labelled = systemverilog(concat!(
        "module top;\n",
        "  int A [1];\n",
        "  int n;\n",
        "  initial begin\n",
        "    lbl: foreach (A[i]) begin : b n = i; end\n",
        "  end\n",
        "endmodule\n",
    ));
    assert!(labelled.diagnostics.is_empty(), "{}", labelled.render());
    for path in ["top.lbl", "top.lbl.b", "top.lbl.unnamedblk1.i"] {
        assert!(labelled.design.find(path).is_some(), "`{path}`");
    }
    assert!(labelled.design.find("top.lbl.i").is_none());

    let refused = systemverilog(concat!(
        "module top;\n",
        "  int A [2];\n",
        "  initial foreach (A[i]) fork break; begin continue; end join\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&refused, Severity::Error),
        [
            "top.sv:3:31: `break` cannot be used inside a fork-join block to control a loop outside the block (IEEE 1800 §12.8)",
            "top.sv:3:44: `continue` cannot be used inside a fork-join block to control a loop outside the block (IEEE 1800 §12.8)",
        ],
        "{}",
        refused.render()
    );
}

/// `foreach` is of IEEE 1800 (§12.7.3): read as Verilog-2005 it is an
/// identifier, and `foreach (A[i]) c = c + 1;` a call of a task nothing
/// declares followed by a syntax error, as Icarus Verilog 13.0 refuses it
/// under `-g2005`. What the references make of it is in the differential
/// test.
#[test]
fn a_foreach_read_as_verilog_2005_is_a_call_of_a_task() {
    let found = plain(concat!(
        "module top;\n",
        "  reg [3:0] A;\n",
        "  integer c;\n",
        "  initial begin\n",
        "    c = 0;\n",
        "    foreach (A[i]) c = c + 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        problems(&found, Severity::Error),
        [
            "top.v:6:20: expected `;`, found `c`",
            "top.v:6:5: a call of a task `foreach` (IEEE 1364-2005 clause 10; IEEE 1800 clause 13) is not elaborated yet",
        ],
        "{}",
        found.render()
    );
    assert!(!found.design.is_complete());
}
