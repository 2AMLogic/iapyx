//! `docs/elaboration-coverage.md` lists every section of the language
//! elaboration reads as done, partial or not started. The table is
//! written by hand, so this test keeps it honest: its rows are the
//! sections the code reports, each with the label and the clauses the code
//! gives it; a status is one of the three, and the block under the table
//! says whether anything is left unread; every row names tests that exist,
//! a test a line of its block; the totals under the table agree with its
//! rows; and a probe of each section elaborates the way its status says.

mod common;

use common::{
    code_tables, coverage_table, crate_dir, defines_function, escaped_cells, is_separator_row,
    read, repo_root, says_nothing, unfenced,
};
use iapyx::design::{Code, DefKind, GateKind, ProcessKind, Section, Severity, SourceUnit};
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx_syntax::Language;
use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

const DOC: &str = "docs/elaboration-coverage.md";
const STATUSES: [&str; 3] = ["done", "partial", "not started"];
const COLUMNS: [&str; 5] = [
    "Section",
    "Clauses",
    "Status",
    "What is not elaborated",
    "Tests",
];
const HERE: &str = "tests/elaboration_coverage.rs";
const DISAGREE: &str = "## Where the references disagree";
const DISAGREEMENTS: &str = "docs/elaboration-coverage/disagreements";
const DIFFERENTIAL: &str = "tests/elaboration_differential";

/// What a probe of a section shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// The whole probe elaborates without a diagnostic.
    Clean,
    /// The probe reports a gap under its own section or the given section.
    Reported(Option<Section>),
}

/// A probe of one section: a text, read as one language.
struct Probe {
    language: Language,
    text: &'static str,
    shown: Shown,
}

const VERILOG: fn(&'static str) -> Probe = |text| Probe {
    language: Language::Verilog2005,
    text,
    shown: Shown::Clean,
};
const SV: fn(&'static str) -> Probe = |text| Probe {
    language: Language::SystemVerilog,
    text,
    shown: Shown::Clean,
};
const UNREAD: fn(&'static str) -> Probe = |text| Probe {
    language: Language::Verilog2005,
    text,
    shown: Shown::Reported(None),
};
const SV_UNREAD: fn(&'static str) -> Probe = |text| Probe {
    language: Language::SystemVerilog,
    text,
    shown: Shown::Reported(None),
};

/// The probe of every section, by the key the table names it by.
fn probes() -> BTreeMap<&'static str, Probe> {
    BTreeMap::from([
        (
            "literals",
            SV(concat!(
                "module top; integer i; real r; string s;\n",
                "  initial begin\n",
                "    i = 8'hFF; i = 'sd3; i = 12'o17; i = 4'bx1; i = 2147483648;\n",
                "    r = 1.5; r = 2.5e-2; s = \"a\\nb\\101\\x41\"; #1ns; i = '0;\n",
                "  end\n",
                "endmodule\n",
            )),
        ),
        (
            "expressions",
            VERILOG(concat!(
                "module top; reg [7:0] a, b, c; integer i;\n",
                "  wire [7:0] w;\n",
                "  initial begin\n",
                "    a = ~&b; a = +b; a = -b; a = !b; a = ~b; a = |b; a = ^b; a = ~^b;\n",
                "    a = (b + c) * 2 - 1 / 1 % 1 ** 2;\n",
                "    a = b << 1 >> 2 <<< 3 >>> 4;\n",
                "    i = (b < c) + (b <= c) + (b > c) + (b >= c);\n",
                "    i = (b == c) + (b != c) + (b === c) + (b !== c);\n",
                "    a = b & c | 1 ^ 1 ~^ 1; a = !b && c || 1;\n",
                "    a = b ? c : 1; a = {b, c[3:0], {2{b[0]}}};\n",
                "    a = b[i]; a = b[c +: 2]; a = b[c -: 2]; a = $clog2(b);\n",
                "  end\n",
                "  assign #(1:2:3) w = b;\n",
                "endmodule\n",
            )),
        ),
        (
            "typing",
            SV(concat!(
                "module top;\n",
                "  localparam [7:0] V = 8'hA5;\n",
                "  localparam N = $countones(V), C = $countbits(V, '1, 'x);\n",
                "  localparam S = $signed(4'(V)), U = $unsigned(V);\n",
                "  localparam real L = $ln($size(V)), R = $rtoi(L), B = $left(V), D = $dimensions(V);\n",
                "endmodule\n",
            )),
        ),
        (
            "system_calls",
            // The calls elaboration reads are held with their arguments, a
            // scope among them; a system task in an expression is refused
            // by a rule no diagnostic of this section reports.
            VERILOG(concat!(
                "module sub; endmodule\n",
                "module top; reg [7:0] x;\n",
                "  initial begin $display(\"a\"); $finish; $my_own_task(1); x = $my_own_function(2); end\n",
                "  initial begin $dumpvars(0, top); $dumpvars(1, u); $printtimescale(u); $dumpports(u, \"p.dump\"); end\n",
                "  sub u();\n",
                "endmodule\n",
            )),
        ),
        (
            "nets",
            // The part of the section the row reads is read whole; what is
            // left is a rule no diagnostic of this section reports.
            VERILOG(concat!(
                "module top; wire clk;\n",
                "  wire w; tri t; tri0 z0; tri1 z1; wand d; wor o; triand ta; trior to;\n",
                "  supply0 gnd; supply1 vdd; trireg (small) c; uwire u;\n",
                "  wire (strong0, weak1) s; wire #(1) d1; wire #(1, 2) d2; wire #(1, 2, 3) d3;\n",
                "  wire wi = clk; wire vectored [3:0] v1; wire scalared [3:0] v2;\n",
                "endmodule\n",
            )),
        ),
        (
            "variables",
            SV_UNREAD(concat!(
                "module top; reg r; reg [3:0] v; integer i; real x; time t; realtime rt;\n",
                "  logic l; bit b; byte by; shortint si; int n; longint li; shortreal sr; string s;\n",
                "  reg [3:0] init = 4'd3; integer count = 0; event src, e = src;\n",
                "endmodule\n",
            )),
        ),
        (
            "arrays",
            SV(concat!(
                "module top; reg mem [0:255]; reg [7:0] m2 [255:0]; reg [-1:-8] m3;\n",
                "  logic [3:0][7:0] pk [0:3]; integer atoms [1:0];\n",
                "  initial begin mem[3] = 1; m2[254] = 8'hff; end\n",
                "endmodule\n",
            )),
        ),
        (
            "dynamic_arrays",
            SV_UNREAD("module top; int q[$]; int d[]; int a[string]; int w[*]; endmodule\n"),
        ),
        (
            "aggregate_types",
            SV_UNREAD(concat!(
                "module top;\n",
                "  struct packed {logic x; logic y;} st; union packed {logic a; logic b;} un;\n",
                "  enum {A, B} e; typedef int t; t x; const int c = 0; chandle h;\n",
                "endmodule\n",
            )),
        ),
        (
            "implicit_nets",
            // A name alone and an operand of an expression alike, in a
            // connection, in a terminal and in a driven concatenation.
            VERILOG(concat!(
                "module top; sub u (o, x); assign x = 1; and g (z, x, ~y);\n",
                "  sub v (~p | q, r); assign {s, t} = 2;\n",
                "endmodule\n",
                "module sub(input a, output b); endmodule\n",
            )),
        ),
        (
            "hierarchy",
            VERILOG(concat!(
                "module top; wire w; mid u1 (.a(w)); mid u2 (.a(w)); endmodule\n",
                "module mid(input a); leaf l (); endmodule\n",
                "module leaf; wire w; endmodule\n",
            )),
        ),
        (
            "instance_arrays",
            // The ports and the terminals bind by bit, an actual of an
            // operator expression, a call and a select of an array word
            // included, and a port of a module takes an element of an
            // unpacked array; an operator expression whose type is no
            // integral one is the part not read.
            UNREAD(concat!(
                "module top; wire [3:0] y, a; wire [1:0] c, d; wire [3:0] words [1:0];\n",
                "  function [3:0] f(input [3:0] x); f = x; endfunction\n",
                "  real q;\n",
                "  buf b[3:0] (y, a); and g[1:0] (c, a[1:0], d);\n",
                "  m u[1:0] (a, y); m v[1:0] (a & y, y); m w[1:0] (f(a), y);\n",
                "  m t[1:0] (words[0], y); buf s[1:0] (c, q + a);\n",
                "endmodule\n",
                "module m(input [3:0] i, output [3:0] o); wire w; endmodule\n",
            )),
        ),
        (
            "ports",
            // A concatenation port whose references differ in direction.
            UNREAD("module m({a, b}); input a; output b; endmodule\n"),
        ),
        (
            "parameters",
            SV_UNREAD("module top; parameter struct packed { logic a; } P = 1; endmodule\n"),
        ),
        (
            "generate",
            VERILOG(concat!(
                "module top; genvar i; wire [3:0] w;\n",
                "  localparam real R = 2.5;\n",
                "  generate\n",
                "    for (i = 0; i < 4; i = i + 1) begin : g assign w[i] = 1; end\n",
                "    if (1) begin : h wire x; end else begin : k wire y; end\n",
                "    case (1) 1: begin : c wire z; end endcase\n",
                "    case (R) 2: begin : s wire v; end 2.5: begin : r wire q; end default: begin : t wire u; end endcase\n",
                "  endgenerate\n",
                "endmodule\n",
            )),
        ),
        (
            "names",
            // The names of objects are read, a scope where a system task
            // takes one, and a call and a `disable` through a hierarchy; a
            // member of an object is not.
            SV_UNREAD(concat!(
                "module top; wire y, z; sub u1 (); logic q; string s;\n",
                "  assign y = u1.x, z = top.y, q = s.len;\n",
                "  initial begin $dumpvars(0, u1); u1.t(1); disable u1.b; end\n",
                "endmodule\n",
                "module sub; wire x; task t; input a; begin end endtask initial begin : b end endmodule\n",
            )),
        ),
        (
            "continuous_assign",
            VERILOG(concat!(
                "module top; wire [3:0] a, b; wire y, z; wire (weak0, strong1) s;\n",
                "  assign y = a[0] & b[1];\n",
                "  assign #5 z = a, z = b;\n",
                "  assign #(1, 2, 3) s = a;\n",
                "  wire w = a;\n",
                "endmodule\n",
            )),
        ),
        (
            "procedural_assign",
            VERILOG(concat!(
                "module top; reg [3:0] r, s; wire clk;\n",
                "  initial begin\n",
                "    r = s; r <= s; r = #2 s; r <= @(posedge clk) s;\n",
                "    assign r = s; deassign r; force r = 0; release r;\n",
                "  end\n",
                "endmodule\n",
            )),
        ),
        (
            "sv_assignments",
            Probe {
                shown: Shown::Reported(Some(Section::SvExpressions)),
                ..SV(concat!(
                    "module top; int x, y;\n",
                    "  initial begin\n",
                    "    x += 1; x++; --x; x <<= 2;\n",
                    "    for (x = 0; x < 4; x++) y = x++;\n",
                    "  end\n",
                    "endmodule\n",
                ))
            },
        ),
        (
            "processes",
            SV(concat!(
                "module top; logic [3:0] q; logic clk;\n",
                "  initial q = 0;\n",
                "  always #5 clk = ~clk;\n",
                "  always_comb q = 1;\n",
                "  always_ff @(posedge clk) q <= 2;\n",
                "  always_latch if (clk) q <= 3;\n",
                "  final $display(\"done\");\n",
                "endmodule\n",
            )),
        ),
        (
            "statements",
            VERILOG(concat!(
                "module top; reg [3:0] r; integer i; event ev; wire w;\n",
                "  initial begin : blk\n",
                "    r = 1; r <= 2; if (r) r = 3; else r = 4;\n",
                "    case (r) 1: r = 5; default: r = 6; endcase\n",
                "    casez (r) 4'b1???: r = 7; endcase casex (r) 4'bx???: r = 8; endcase\n",
                "    for (i = 0; i < 4; i = i + 1) r = r + 1;\n",
                "    while (i) i = i - 1; repeat (3) #1 r = 1; forever @w r = ~r;\n",
                "    wait (w) -> ev; #5 r = 1; @(posedge w or negedge r[0]) r = 1; @* r = w;\n",
                "    begin : inner disable inner; end fork r = 1; r = 2; join\n",
                "    ; disable blk;\n",
                "  end\n",
                "  initial $display(\"r=%0d\", r);\n",
                "endmodule\n",
            )),
        ),
        (
            "local_declarations",
            // A block's parameters and variables, in a module declared
            // `automatic`, whose block variables inherit its lifetime.
            SV(concat!(
                "module automatic top;\n",
                "  initial begin : b\n",
                "    localparam p = 1;\n",
                "    int i;\n",
                "    int k = i + p;\n",
                "  end\n",
                "endmodule\n",
            )),
        ),
        (
            "sv_statements",
            SV_UNREAD(concat!(
                "module top; int x; int a[4]; logic clk; event ev;\n",
                "  initial begin\n",
                "    do x++; while (x); foreach (a[i]) ;\n",
                "    while (x) begin break; continue; end\n",
                "    wait_order(ev, ev);\n",
                "    randsequence(main) main : { x = 1; }; endsequence\n",
                "    cb; ##2 ;\n",
                "  end\n",
                "  initial begin ->> ev; fork x = 1; join_none disable fork; wait fork; end\n",
                // The cycle delay waits for the default clocking block.
                "  default clocking cb @(posedge clk); endclocking\n",
                "endmodule\n",
            )),
        ),
        (
            "tasks_functions",
            // The tasks and functions of the design are held with their calls,
            // a call through a hierarchy among them, and a default value of an
            // `output`, an `inout` or a `ref` argument; an unpacked array
            // concatenation as an initializer of a variable a function declares
            // is not read.
            SV_UNREAD(concat!(
                "module child; function f; input a; f = a; endfunction endmodule\n",
                "module top; reg r;\n",
                "  function f; input a; f = a; endfunction\n",
                "  task t; input a; $display(a); endtask\n",
                "  function automatic int d; int c[2] = {1, 2}; return c[0]; endfunction\n",
                "  child u();\n",
                "  initial begin r = f(1); t(2); r = u.f(1); r = d(); end\n",
                "endmodule\n",
            )),
        ),
        (
            "gates",
            VERILOG(concat!(
                "module top; wire y, a, b, c, d, o1, o2;\n",
                "  and g1 (y, a, b); nand (y, a, b); or (y, a, b); nor (y, a, b);\n",
                "  xor (y, a, b); xnor (y, a, b); buf (o1, o2, a); not (o1, o2, a);\n",
                "  bufif0 (y, a, b); bufif1 (y, a, b); notif0 (y, a, b); notif1 (y, a, b);\n",
                "  nmos (y, a, b); pmos (y, a, b); cmos (y, a, b, c); rnmos (y, a, b);\n",
                "  rpmos (y, a, b); rcmos (y, a, b, c);\n",
                "  tran (y, a); tranif0 (y, a, b); tranif1 (y, a, b); rtran (y, a);\n",
                "  rtranif0 (y, a, b); rtranif1 (y, a, b); pullup (y); pulldown (y);\n",
                "  and (strong0, pull1) #5 g2 (d, a, b);\n",
                "endmodule\n",
            )),
        ),
        (
            "udps",
            VERILOG(concat!(
                "module top; wire [1:0] y, a; udp1 u (y[0], a[0]); udp1 v[1:0] (y, a); endmodule\n",
                "primitive udp1(out, a); output out; input a; table 0 : 0; 1 : 1; endtable endprimitive\n",
            )),
        ),
        (
            "specify",
            UNREAD(concat!(
                "module top(input a, b, output y); assign y = a & b;\n",
                "  specparam t = 1;\n",
                "  specify specparam u = 1; specparam [3:0] PATHPULSE$ = (1, 2); (a => y) = 1; (b *> y) = (1, 2); $setup(a, posedge b, 1); $hold(posedge b, u.a, 1);\n",
                "  endspecify\n",
                "endmodule\n",
            )),
        ),
        (
            "time_scales",
            SV(concat!(
                "`timescale 1ns / 10ps\n",
                "module a; wire w; endmodule\n",
                "module b; timeunit 1ps; timeprecision 1fs; wire w; endmodule\n",
                "`timescale 100ns\n",
                "module c; wire w; endmodule\n",
            )),
        ),
        (
            "packages",
            SV_UNREAD(concat!(
                "package pk; localparam int N = 3; int v; task t; endtask endpackage\n",
                "module top; import pk::*; wire [N:0] w; initial v = pk::N; endmodule\n",
            )),
        ),
        (
            "interfaces",
            SV_UNREAD(concat!(
                "interface itf; logic x; modport m(input x); endinterface\n",
                "module top(itf.m p, output logic y); assign y = p.x; endmodule\n",
            )),
        ),
        ("programs", SV_UNREAD("program pg; initial ; endprogram\nmodule top; wire w; endmodule\n")),
        ("classes", SV_UNREAD("class c; int x; endclass\nmodule top; wire w; endmodule\n")),
        (
            "checkers",
            SV_UNREAD("checker chk; endchecker\nmodule top; wire w; endmodule\n"),
        ),
        (
            "assertions",
            SV_UNREAD(concat!(
                "module top; logic x;\n",
                "  default disable iff x;\n",
                "  property pr; x |-> x; endproperty sequence sq; x ##1 x; endsequence\n",
                "  initial assert (x) else $error(\"e\");\n",
                "  assert property (@(posedge x) x |=> x);\n",
                "endmodule\n",
            )),
        ),
        (
            "clocking",
            // The declarations are read, and with them the event of a block
            // in an event control and a drive and a read through a block; a
            // clocking block statement is not.
            SV(concat!(
                "module top; logic x; int n, q;\n",
                "  default clocking cb @(posedge x); input n; output q; endclocking\n",
                "  initial begin\n",
                "    @(cb) n = 1;\n",
                "    ##1 cb.q <= 2;\n",
                "    n = cb.n;\n",
                "  end\n",
                "endmodule\n",
            )),
        ),
        ("coverage", SV_UNREAD("module top; logic x; covergroup cg; endgroup endmodule\n")),
        (
            "constraints",
            SV_UNREAD("module top; int x; constraint other::c { x > 0; } endmodule\n"),
        ),
        (
            "config",
            UNREAD("module top; wire w; endmodule\nconfig cfg; design top; endconfig\n"),
        ),
        ("bind", SV_UNREAD("module top; wire w; endmodule\nmodule other; endmodule\nbind top other u ();\n")),
        (
            "dpi",
            SV_UNREAD("module top; import \"DPI-C\" function void f(); endmodule\n"),
        ),
        (
            "sv_expressions",
            SV_UNREAD(concat!(
                "module top; int x, y;\n",
                "  let max2(a, b) = (a > b) ? a : b;\n",
                "  initial begin\n",
                "    x = int'(y); x = x inside {1}; if (x matches 1) ; x = {>>{y}}; x = new [4];\n",
                "  end\n",
                "endmodule\n",
            )),
        ),
        ("macros", UNREAD("`define W 1\nmodule top; `W wire w; endmodule\n")),
        (
            "attributes",
            VERILOG(concat!(
                "module top; (* keep *) wire w; (* full_case *) assign w = 1;\n",
                "  reg b, c, d; reg [3:0] r;\n",
                "  initial begin\n",
                "    (* k *) r = b + (* k *) c;\n",
                "    r = !(* k *) b; r = b ? (* k *) c : d;\n",
                "  end\n",
                "endmodule\n",
            )),
        ),
    ])
}

fn elaborate_probe(probe: &Probe) -> Elaborated {
    let unit = SourceUnit::file("probe.v", Arc::from(probe.text));
    elaborate(
        vec![SourceFile::with_source(
            probe.language.parse(probe.text),
            unit,
        )],
        None,
    )
}

/// Elaborates the probe of a section and checks what it shows against the
/// status of the section's row.
fn probe_section(id: &str, status: &str) {
    let probe = probes()
        .remove(id)
        .unwrap_or_else(|| panic!("no probe for `{id}`"));
    let found = elaborate_probe(&probe);
    let section = Section::from_id(id).expect("a section of the code");
    let errors: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    match (status, probe.shown) {
        ("done", Shown::Clean) => {
            assert!(
                found.diagnostics.is_empty(),
                "`{id}` is done, but its probe reports:\n{}",
                found.render()
            );
            assert!(found.design.is_complete(), "`{id}` is read whole");
        }
        ("not started" | "partial", Shown::Reported(reported_under)) => {
            let expected = reported_under.unwrap_or(section);
            assert!(
                errors.iter().any(|diagnostic| {
                    diagnostic.code == Code::Unsupported && diagnostic.section == Some(expected)
                }),
                "`{id}` is {status}, but its probe reports no gap under {expected:?}:\n{}",
                found.render()
            );
            assert!(
                !found.design.is_complete(),
                "`{id}` is {status}, so the design is not complete"
            );
            for diagnostic in &errors {
                assert!(
                    matches!(diagnostic.code, Code::Unsupported | Code::Undeclared),
                    "`{id}` is {status}, and its probe reports more than unread constructs:\n{}",
                    diagnostic.render(&found.design.sources)
                );
            }
        }
        ("partial", Shown::Clean) => {
            // The part of the section the row reads is read whole: a probe
            // of it reports nothing.
            assert!(
                found.diagnostics.is_empty(),
                "`{id}` is {status}, and its probe of what is read reports:\n{}",
                found.render()
            );
        }
        (status, shown) => panic!("`{id}` is {status} in the table, and its probe is {shown:?}"),
    }
}

macro_rules! section_test {
    ($($id:ident),* $(,)?) => {
        $(
            #[test]
            fn $id() {
                let table = coverage_table(&read(DOC), &COLUMNS, code_tables);
                let id = stringify!($id);
                let row = row_of(&table.rows, id);
                probe_section(id, &row[2]);
            }
        )*
    };
}

fn row_of<'a>(table: &'a [Vec<String>], id: &str) -> &'a [String] {
    let section = Section::from_id(id).expect("a section of the code");
    table
        .iter()
        .find(|row| row[0] == section.label())
        .unwrap_or_else(|| panic!("no row for `{id}`"))
}

section_test!(
    literals,
    expressions,
    typing,
    system_calls,
    nets,
    variables,
    arrays,
    dynamic_arrays,
    aggregate_types,
    implicit_nets,
    hierarchy,
    instance_arrays,
    ports,
    parameters,
    generate,
    names,
    continuous_assign,
    procedural_assign,
    sv_assignments,
    processes,
    statements,
    local_declarations,
    sv_statements,
    tasks_functions,
    gates,
    udps,
    specify,
    time_scales,
    packages,
    interfaces,
    programs,
    classes,
    checkers,
    assertions,
    clocking,
    coverage,
    constraints,
    config,
    bind,
    dpi,
    sv_expressions,
    macros,
    attributes,
);

#[test]
fn every_row_is_a_section_with_its_label_its_clauses_and_a_status() {
    let table = coverage_table(&read(DOC), &COLUMNS, code_tables);
    assert_eq!(table.rows.len(), Section::ALL.len());
    let mut seen = Vec::new();
    for row in &table.rows {
        assert_eq!(row.len(), COLUMNS.len(), "{row:?}");
        let section = Section::ALL
            .iter()
            .copied()
            .find(|section| section.label() == row[0])
            .unwrap_or_else(|| panic!("no section is labelled {}", row[0]));
        assert!(!seen.contains(&section), "{} is listed twice", section.id());
        seen.push(section);
        assert_eq!(
            row[1],
            section.citation(),
            "the clauses of {}",
            section.id()
        );
        assert!(
            STATUSES.contains(&row[2].as_str()),
            "the status of {}",
            section.id()
        );
        check_what_is_left(section.id(), &row[2], &row[3]);
    }
    for section in Section::ALL {
        assert!(seen.contains(section), "{} has no row", section.id());
    }
}

/// Holds what a row says is not elaborated to its status: a row that is
/// done says nothing, and every other row says something, which an item of
/// formatting alone does not.
fn check_what_is_left(id: &str, status: &str, not_elaborated: &str) {
    let nothing = if status == "done" {
        not_elaborated.is_empty()
    } else {
        says_nothing(not_elaborated)
    };
    assert_eq!(
        nothing,
        status == "done",
        "{id} is {status}, so what is not elaborated of it is {}",
        if nothing { "nothing" } else { "said" }
    );
}

#[test]
fn a_row_says_what_its_status_says_is_left() {
    check_what_is_left("literals", "done", "");
    check_what_is_left("ports", "partial", "A concatenation port is not read.");
}

#[test]
#[should_panic(expected = "ports is partial, so what is not elaborated of it is nothing")]
fn a_code_span_around_a_space_does_not_say_what_is_left() {
    check_what_is_left("ports", "partial", "` `");
}

/// The lines of a row's `Tests`: a test a line, as `tests/file.rs::name`.
fn check_tests_cell(section: &str, cell: &str) {
    let mut here = false;
    for test in cell.replace('`', "").lines().map(str::trim) {
        let (file, name) = test
            .split_once("::")
            .filter(|(file, _)| file.starts_with("tests/"))
            .unwrap_or_else(|| panic!("{test:?} does not name a test of this crate"));
        let generated = file == HERE && probes().contains_key(name);
        assert!(
            generated || defines_function(&crate_dir().join(file), name),
            "{section} does not define `{name}`"
        );
        here |= file == HERE;
    }
    assert!(here, "{section} names no test of {HERE}");
}

#[test]
fn every_row_names_tests_that_exist() {
    let table = coverage_table(&read(DOC), &COLUMNS, code_tables);
    for row in &table.rows {
        check_tests_cell(&row[0], &row[4]);
    }
}

#[test]
fn a_repeated_separator_keeps_the_test_path_relative_to_the_crate() {
    check_tests_cell(
        "literals",
        "tests/elaboration_coverage.rs::literals\n\
         tests//elaboration.rs::integer_literals_take_the_size_the_base_and_the_digits_give",
    );
}

#[test]
fn the_totals_agree_with_the_table() {
    let document = read(DOC);
    let table = coverage_table(&document, &COLUMNS, code_tables);
    let mut counts = BTreeMap::new();
    for row in &table.rows {
        *counts.entry(row[2].as_str()).or_insert(0) += 1;
    }
    let total = format!(
        "{} rows: {} done, {} partial, {} not started.",
        table.rows.len(),
        counts.get("done").copied().unwrap_or(0),
        counts.get("partial").copied().unwrap_or(0),
        counts.get("not started").copied().unwrap_or(0)
    );
    assert!(
        document.contains(&total),
        "the document does not say `{total}`"
    );
}

/// The lines of the table under `## Where the references disagree`: its
/// header, its separator and a line a row.
fn disagreement_table(document: &str) -> Vec<&str> {
    let mut lines = unfenced(document).into_iter();
    lines
        .find(|line| line.trim() == DISAGREE)
        .unwrap_or_else(|| panic!("{DOC} has no `{DISAGREE}` heading"));
    lines
        .take_while(|line| !line.starts_with('#'))
        .filter(|line| line.trim_start().starts_with('|'))
        .collect()
}

/// The tests a row names, each the file it is in and the function:
/// `<file>.rs::<name>`, written in code or in prose. The file is a path
/// from the root of the crate, as `tests/elaboration.rs`, or from the root
/// of the repository, as `iapyx-syntax/tests/syntax.rs`.
fn named_tests(row: &str) -> Vec<(String, String)> {
    const RS: &str = ".rs::";
    let is_path = |character: char| character.is_ascii_alphanumeric() || "._/-".contains(character);
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(found_at) = row[at..].find(RS) {
        let end = at + found_at;
        let start = row[..end]
            .char_indices()
            .rev()
            .find(|(_, character)| !is_path(*character))
            .map_or(0, |(at, character)| at + character.len_utf8());
        let path = &row[start..end + ".rs".len()];
        let name = &row[end + RS.len()..];
        let name_end = name
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
            .unwrap_or(name.len());
        if path.contains("tests/") && name_end > 0 {
            found.push((path.to_owned(), name[..name_end].to_owned()));
        }
        at = end + RS.len() + name_end;
    }
    found
}

/// Whether a test a row names is one of this repository: a path from the
/// root of the crate names a file of the crate, and any other a file of the
/// repository.
fn test_exists(file: &str, name: &str) -> bool {
    let base = if file.starts_with("tests/") {
        crate_dir()
    } else {
        repo_root()
    };
    defines_function(&base.join(file), name)
}

/// What keeps a file of the directory of the disagreements from being a row
/// of the table (CONTRIBUTING.md, "Everything else"): a name in lower case
/// of two words at least, `<issue>-<words>.md`, the first word the issue
/// when there is one; the header of the table, `header`, the separator and
/// one row, and nothing else; five cells, none empty; and a test that
/// exists and pins the disagreement, one of them of the differential test.
/// The problems name the file and its line.
fn disagreement_problems(name: &str, text: &str, header: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let named = name.strip_suffix(".md").is_some_and(|stem| {
        let words: Vec<&str> = stem.split('-').collect();
        words.len() >= 2
            && words.iter().all(|word| {
                !word.is_empty()
                    && word
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            })
    });
    if !named {
        problems.push(format!(
            "{name}: the name is `<issue>-<words>.md` in lower case, two words at least"
        ));
    }
    let lines: Vec<&str> = text.lines().collect();
    if lines
        .first()
        .is_none_or(|line| line.trim() != header.trim())
    {
        problems.push(format!(
            "{name}:1: a disagreement file opens with the header of the table, `{}`",
            header.trim()
        ));
    }
    if lines
        .get(1)
        .is_none_or(|line| !is_separator_row(&escaped_cells(line)))
    {
        problems.push(format!(
            "{name}:2: the second line is the separator of the table"
        ));
    }
    if lines.len() != 3 {
        problems.push(format!(
            "{name}: holds the header, the separator and one row, and has {} lines",
            lines.len()
        ));
    }
    if let Some(row) = lines.get(2) {
        let cells = escaped_cells(row);
        let wanted = escaped_cells(header).len();
        if cells.len() != wanted {
            problems.push(format!(
                "{name}:3: the row has {} cells, and the table {wanted}",
                cells.len()
            ));
        }
        for (index, cell) in cells.iter().enumerate() {
            if cell.is_empty() {
                problems.push(format!("{name}:3: cell {} is empty", index + 1));
            }
        }
        let tests = named_tests(row);
        if tests.is_empty() {
            problems.push(format!(
                "{name}:3: the row names no test, as `tests/<file>.rs::<name>`"
            ));
        }
        for (file, test) in &tests {
            if !test_exists(file, test) {
                problems.push(format!("{name}:3: no test `{file}::{test}` exists"));
            }
        }
        if !tests.iter().any(|(file, _)| {
            file == &format!("{DIFFERENTIAL}.rs") || file.starts_with(&format!("{DIFFERENTIAL}/"))
        }) {
            problems.push(format!(
                "{name}:3: the row names no test of the differential test, `{DIFFERENTIAL}`"
            ));
        }
    }
    problems
}

/// A disagreement recorded after the table was complete is a row in a file
/// of its own under the directory (#1046). Nearly every change added its
/// row to the end of the one table, so two concurrent changes always
/// conflicted, though each only added a line.
#[test]
fn every_disagreement_after_the_table_is_a_row_in_a_file_of_its_own() {
    let document = read(DOC);
    let table = disagreement_table(&document);
    let [header, separator, ..] = table.as_slice() else {
        panic!("the table of the disagreements has no header")
    };
    assert!(
        is_separator_row(&escaped_cells(separator)),
        "the second line of the table is its separator: {separator}"
    );
    let mut names: Vec<String> = fs::read_dir(repo_root().join(DISAGREEMENTS))
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| !name.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut problems = Vec::new();
    for name in names {
        let relative = format!("{DISAGREEMENTS}/{name}");
        if !repo_root().join(&relative).is_file() {
            problems.push(format!("{relative}: not a file"));
            continue;
        }
        let found = disagreement_problems(&name, &read(&relative), header);
        problems.extend(
            found
                .iter()
                .map(|problem| format!("{DISAGREEMENTS}/{problem}")),
        );
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_disagreement_file_out_of_form_is_reported() {
    const HEADER: &str = "| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |";
    const SEPARATOR: &str = "|---|---|---|---|---|";
    const ROW: &str = "| A `.*` written twice, and `a \\| b` | accepts | refuses | rejects | The regression is `tests/elaboration_differential.rs::the_references_and_iapyx_reject_the_same_bad_elaboration`. |";
    let good = format!("{HEADER}\n{SEPARATOR}\n{ROW}\n");
    for name in [
        "repeated-wildcard-connection.md",
        "1046-repeated-wildcard.md",
    ] {
        assert!(
            disagreement_problems(name, &good, HEADER).is_empty(),
            "{name}: {good}"
        );
    }
    let another = "| Another `.*` | accepts | refuses | rejects | No test. |";
    let cases = [
        ("Repeated-Wildcard.md", good.clone(), "the name is"),
        ("wildcard.md", good.clone(), "the name is"),
        (
            "1046-wildcard.md",
            format!(
                "| Construct | Icarus Verilog 12.0 | Verilator 5.054 | iapyx | Clause |\n{SEPARATOR}\n{ROW}\n"
            ),
            "opens with the header of the table",
        ),
        (
            "1046-wildcard.md",
            format!("{HEADER}\n{ROW}\n"),
            "the separator of the table",
        ),
        (
            "1046-wildcard.md",
            format!("{good}{another}\n"),
            "one row, and has 4 lines",
        ),
        (
            "1046-wildcard.md",
            format!("{HEADER}\n{SEPARATOR}\n| a | b | c | d |\n"),
            "4 cells, and the table 5",
        ),
        (
            "1046-wildcard.md",
            format!("{HEADER}\n{SEPARATOR}\n| a | b | c |  | e |\n"),
            "cell 4 is empty",
        ),
        (
            "1046-wildcard.md",
            format!("{HEADER}\n{SEPARATOR}\n| a | b | c | d | No regression. |\n"),
            "names no test",
        ),
        (
            "1046-wildcard.md",
            format!(
                "{HEADER}\n{SEPARATOR}\n| a | b | c | d | `tests/elaboration_differential.rs::no_such_test_is_written_here`. |\n"
            ),
            "no test `tests/elaboration_differential.rs::no_such_test_is_written_here` exists",
        ),
        (
            "1046-wildcard.md",
            format!(
                "{HEADER}\n{SEPARATOR}\n| a | b | c | d | `tests/elaboration_coverage.rs::the_totals_agree_with_the_table`. |\n"
            ),
            "names no test of the differential test",
        ),
    ];
    for (name, text, expected) in cases {
        let problems = disagreement_problems(name, &text, HEADER);
        assert!(
            problems.iter().any(|problem| problem.contains(expected)),
            "{name}: {problems:?} reports nothing with `{expected}`"
        );
    }
}

#[test]
fn an_escaped_pipe_stays_in_its_cell() {
    assert_eq!(escaped_cells("| a \\| b | c |"), ["a \\| b", "c"]);
    assert_eq!(escaped_cells("|---|---|---|---|---|"), ["---"; 5]);
    let found = named_tests(
        "`tests/a.rs::b`, tests/ alone, `iapyx-syntax/tests/syntax.rs::e`, \
         `tests//c.rs::d` and `tests/elaboration_differential/x.rs::f`.",
    );
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(file, name)| (file.as_str(), name.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("tests/a.rs", "b"),
            ("iapyx-syntax/tests/syntax.rs", "e"),
            ("tests//c.rs", "d"),
            ("tests/elaboration_differential/x.rs", "f"),
        ]
    );
}

/// A row that cites a test of a module of the directory was written once
/// the directory existed, so it is a file of its own: the end of the table
/// is a line two changes still meet on.
#[test]
fn no_row_of_the_table_names_a_test_of_a_module_of_the_directory() {
    let document = read(DOC);
    let table = disagreement_table(&document);
    for row in &table[2..] {
        for (file, name) in named_tests(row) {
            assert!(
                !file.starts_with(&format!("{DIFFERENTIAL}/")),
                "`{file}::{name}` is a test of a module of `{DIFFERENTIAL}/`, so its \
                 disagreement is a file of its own under `{DISAGREEMENTS}/`, not a row \
                 of the table"
            );
        }
    }
}

#[test]
fn a_probe_that_elaborates_whole_is_not_reported_under_its_section() {
    // The other side of every row's check: a clean probe reports nothing.
    let found = elaborate_probe(&probes().remove("literals").unwrap());
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
}

/// What the row of the expressions of IEEE 1800 says of an assignment
/// pattern as a target (§10.9): held over an unpacked array, in each kind of
/// assignment, and reported under the section over a packed value.
#[test]
fn a_pattern_target_over_an_unpacked_array_is_held_and_one_over_a_packed_value_is_reported() {
    let held = elaborate_probe(&SV(concat!(
        "module top; typedef int a_t[2]; typedef logic n_t[2];\n",
        "  int a, b, c[2]; wire p, q, r, s, w[2];\n",
        "  initial begin '{a, b} = c; a_t'{a, b} = c; '{a, b} <= c; a_t'{a, b} <= c; end\n",
        "  assign '{p, q} = w; assign n_t'{r, s} = w;\n",
        "endmodule\n",
    )));
    assert!(held.diagnostics.is_empty(), "{}", held.render());
    assert!(held.design.is_complete());

    let reported = elaborate_probe(&SV(concat!(
        "module top; typedef logic [1:0] v_t; logic a, b; v_t v;\n",
        "  initial v_t'{a, b} = v;\n",
        "endmodule\n",
    )));
    let [diagnostic] = &reported.diagnostics[..] else {
        panic!("{}", reported.render())
    };
    assert_eq!(diagnostic.code, Code::Unsupported);
    assert_eq!(diagnostic.section, Some(Section::SvExpressions));
    assert!(!reported.design.is_complete());
}

/// The text of the statement of every procedural process of a design.
fn bodies(found: &Elaborated) -> Vec<String> {
    let design = &found.design;
    design
        .roots()
        .iter()
        .flat_map(|root| design.processes_of(*root))
        .filter_map(|id| match &design.process(id).kind {
            ProcessKind::Procedural { body, .. } => Some(design.stmt_text(*body)),
            _ => None,
        })
        .collect()
}

#[test]
fn an_attribute_instance_is_read_after_an_operator_and_rejected_before_an_operand() {
    // What the row says of attribute instances. After an operator the
    // instance is read and dropped, and the operand is intact; before a bare
    // operand it is a syntax error, and the operand is intact too. Icarus
    // Verilog 13.0 rejects the second kind and Verilator 5.054 accepts it.
    const MESSAGE: &str = "an attribute instance may stand before an operand only after a unary operator, a binary operator or the `?` of a conditional";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let probe = probes().remove("attributes").unwrap();
        let found = elaborate_probe(&Probe { language, ..probe });
        assert!(
            found.diagnostics.is_empty(),
            "{language:?}:\n{}",
            found.render()
        );
        assert!(found.design.is_complete(), "{language:?}");
        assert_eq!(
            bodies(&found),
            ["begin r = b + c; r = !b; r = b ? c : d; end"],
            "{language:?}"
        );
        for (text, kept) in [
            (
                "module top; reg b, c; reg [3:0] r; initial r = {(* k *) b, c}; endmodule\n",
                "r = {b, c};",
            ),
            (
                "module top; reg b; reg [3:0] r; initial r = {2{(* k *) b}}; endmodule\n",
                "r = {2{b}};",
            ),
        ] {
            let probe = Probe {
                language,
                text,
                shown: Shown::Clean,
            };
            let found = elaborate_probe(&probe);
            let errors: Vec<_> = found
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == Severity::Error)
                .collect();
            let [error] = errors.as_slice() else {
                panic!("{language:?}: one error for {text}:\n{}", found.render())
            };
            assert_eq!(
                error.code,
                Code::Syntax,
                "{language:?}:\n{}",
                found.render()
            );
            assert_eq!(error.message, MESSAGE, "{language:?}");
            assert_eq!(
                found.design.sources().text(error.loc.expect("a location")),
                Some("("),
                "{language:?}"
            );
            assert!(
                found.design.is_complete(),
                "{language:?}:\n{}",
                found.render()
            );
            assert_eq!(bodies(&found), [kept], "{language:?}:\n{}", found.render());
        }
    }
}

/// Every gate and switch type by its keyword (IEEE 1364-2005 clause 7; IEEE
/// 1800 clause 28), in the order a design defines them, which is the order
/// the `gates` probe instantiates them in. It is written out here and read
/// from no list of the crate, so a type the crate leaves out, repeats, moves
/// or spells another way is one the tests below disagree with.
const GATE_KEYWORDS: [(&str, GateKind); 26] = [
    ("and", GateKind::And),
    ("nand", GateKind::Nand),
    ("or", GateKind::Or),
    ("nor", GateKind::Nor),
    ("xor", GateKind::Xor),
    ("xnor", GateKind::Xnor),
    ("buf", GateKind::Buf),
    ("not", GateKind::Not),
    ("bufif0", GateKind::Bufif0),
    ("bufif1", GateKind::Bufif1),
    ("notif0", GateKind::Notif0),
    ("notif1", GateKind::Notif1),
    ("nmos", GateKind::Nmos),
    ("pmos", GateKind::Pmos),
    ("cmos", GateKind::Cmos),
    ("rnmos", GateKind::Rnmos),
    ("rpmos", GateKind::Rpmos),
    ("rcmos", GateKind::Rcmos),
    ("tran", GateKind::Tran),
    ("tranif0", GateKind::Tranif0),
    ("tranif1", GateKind::Tranif1),
    ("rtran", GateKind::Rtran),
    ("rtranif0", GateKind::Rtranif0),
    ("rtranif1", GateKind::Rtranif1),
    ("pullup", GateKind::Pullup),
    ("pulldown", GateKind::Pulldown),
];

#[test]
fn the_gates_probe_holds_every_gate_under_the_definition_of_its_keyword() {
    // What the row says of gates, held to the design and not to the
    // diagnostics alone: a gate whose type has no definition is left out of
    // the design without a word, so a probe that reports nothing is no
    // evidence that every gate of it was read. The probe instantiates every
    // type once, in the order of the table, and `and` a second time.
    let written = (0..GATE_KEYWORDS.len()).chain([0]);
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let probe = probes().remove("gates").unwrap();
        let found = elaborate_probe(&Probe { language, ..probe });
        assert!(
            found.diagnostics.is_empty(),
            "{language:?}:\n{}",
            found.render()
        );
        let design = &found.design;
        // The definitions are numbered as they are added: every type once,
        // in the order of the table, and the module after them.
        let defined: Vec<(&str, DefKind)> = design
            .defs()
            .iter()
            .map(|def| (def.name.as_str(), def.kind))
            .collect();
        let expected: Vec<(&str, DefKind)> = GATE_KEYWORDS
            .iter()
            .map(|(keyword, kind)| (*keyword, DefKind::Gate(*kind)))
            .chain([("top", DefKind::Module)])
            .collect();
        assert_eq!(defined, expected, "{language:?}");
        // An instance a gate written, each under the definition of its own
        // keyword.
        let top = design.roots()[0];
        let children = design.children(top);
        let held: Vec<(usize, DefKind)> = children
            .iter()
            .map(|child| {
                let def = design.instance(*child).def;
                (def.index(), design.def(def).kind)
            })
            .collect();
        let expected: Vec<(usize, DefKind)> = written
            .clone()
            .map(|index| (index, DefKind::Gate(GATE_KEYWORDS[index].1)))
            .collect();
        assert_eq!(held, expected, "{language:?}");
        // A process an instance, in the order of the instances.
        let evaluated: Vec<_> = design
            .processes_of(top)
            .filter_map(|process| match &design.process(process).kind {
                ProcessKind::Gate { instance, .. } => Some(*instance),
                _ => None,
            })
            .collect();
        assert_eq!(evaluated, children, "{language:?}");
    }
}

#[test]
fn a_gate_type_is_named_by_its_keyword_in_lower_case_alone() {
    for (keyword, kind) in GATE_KEYWORDS {
        assert_eq!(GateKind::from_name(keyword), Some(kind), "{keyword}");
        assert_eq!(kind.name(), keyword);
        // Every keyword is defined in lower case only (IEEE 1364-2005 §3.7.2).
        assert_eq!(GateKind::from_name(&keyword.to_uppercase()), None);
    }
    for other in ["", "and ", "andx", "tranif", "pull", "primitive", "supply0"] {
        assert_eq!(GateKind::from_name(other), None, "{other:?}");
    }
}
