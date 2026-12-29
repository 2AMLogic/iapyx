//! The read-only VPI lookup over an elaborated design (`iapyx::vpi`).
//!
//! Expected values follow IEEE 1800-2017 and were compared with a run of
//! Icarus Verilog 13.0 through a VPI application; where the two differ the
//! test says so, and `docs/vpi.md` records it under "Object lookup".

mod common;

use std::sync::Arc;

use common::{code_tables, read};
use iapyx::design::{Design, Dim, Direction, SourceUnit};
use iapyx::elab::{elaborate, SourceFile};
use iapyx::vpi::{Handle, Lookup, ObjectType, Relation, Unavailable};
use iapyx_syntax::Language;

fn design(text: &str) -> Design {
    elaborated(text, &[])
}

/// The design of `text`, which reports the errors `expected` names and no
/// other.
fn elaborated(text: &str, expected: &[&str]) -> Design {
    let unit = SourceUnit::file("top.sv", Arc::from(text));
    let elaborated = elaborate(
        vec![SourceFile::with_source(
            Language::SystemVerilog.parse(text),
            unit,
        )],
        None,
    );
    let report = elaborated.render();
    let errors: Vec<&str> = report.lines().filter(|l| l.contains(" error: ")).collect();
    assert_eq!(errors.len(), expected.len(), "{report}");
    for (error, part) in errors.iter().zip(expected) {
        assert!(error.contains(part), "{report}");
    }
    elaborated.design
}

fn get(lookup: &Lookup, path: &str) -> Handle {
    lookup
        .find(None, path)
        .unwrap_or_else(|| panic!("`{path}` is not found"))
}

fn names(lookup: &Lookup, reference: Option<Handle>, relation: Relation) -> Vec<String> {
    lookup
        .iterate(reference, relation)
        .map(|item| lookup.name(item).unwrap_or_default())
        .collect()
}

fn ranges(lookup: &Lookup, object: Handle) -> Vec<Dim> {
    lookup
        .iterate(Some(object), Relation::Range)
        .map(|range| lookup.bounds(range).unwrap())
        .collect()
}

const HIERARCHY: &str = r"
`timescale 1ns/1ps
module leaf #(parameter W = 2) (input wire a);
    wire [W-1:0] w;
endmodule
module top;
    parameter P = 4;
    localparam signed [-1:-4] Q = 2;
    wire signed [-2:5] n;
    wire \esc.net ;
    reg s;
    leaf u[1:0] (.a(s));
    leaf #(.W(3)) \esc.inst (.a(s));
    genvar j;
    for (j = 0; j < 2; j = j + 1) begin : g
        wire x;
        leaf inner (.a(x));
    end
    if (1) begin wire y; end
    if (1) begin : named wire z; end
    and g1(n[0], s, s);
    tran (n[1], n[2]);
    initial begin : blk
        reg inner;
        inner = 0;
    end
    function automatic int f(input int v); return v; endfunction
endmodule
";

#[test]
fn names_resolve_from_the_roots_and_from_a_scope() {
    let design = design(HIERARCHY);
    let lookup = Lookup::new(&design);
    let top = get(&lookup, "top");
    for (path, kind) in [
        (r"top.\esc.net ", ObjectType::Net),
        (r"top.\esc.inst ", ObjectType::Module),
        (r"top.\esc.inst .a", ObjectType::Net),
        ("top.named", ObjectType::GenScope),
        ("top.named.z", ObjectType::Net),
        ("top.genblk2", ObjectType::GenScope),
        ("top.genblk2.y", ObjectType::Net),
        ("top.g[1]", ObjectType::GenScope),
        ("top.g[1].x", ObjectType::Net),
        ("top.g[1].inner.w", ObjectType::Net),
        ("top.u[1]", ObjectType::Module),
        ("top.u[0].a", ObjectType::Net),
        ("top.blk.inner", ObjectType::Reg),
    ] {
        let found = get(&lookup, path);
        assert_eq!(lookup.object_type(found), Ok(kind), "{path}");
        assert_eq!(lookup.full_name(found).as_deref(), Ok(path));
        let relative = &path["top.".len()..];
        assert_eq!(lookup.find(Some(top), relative), Some(found), "{relative}");
    }
    let block = get(&lookup, "top.g[1]");
    assert_eq!(
        lookup.find(Some(block), "x"),
        lookup.find(None, "top.g[1].x")
    );
    assert_eq!(
        lookup.find(Some(block), "inner.w"),
        lookup.find(None, "top.g[1].inner.w")
    );
    // A relative name does not search upward, and an object holds no names.
    assert_eq!(lookup.find(Some(block), "s"), None);
    let x = get(&lookup, "top.g[1].x");
    assert_eq!(lookup.find(Some(x), "x"), None);
    for missing in [
        "",
        "nothing",
        "top.missing",
        "top.g[2]",
        "top.u",
        "top.genblk1",
    ] {
        assert_eq!(lookup.find(None, missing), None, "{missing}");
    }
    assert_eq!(lookup.find(Some(top), "missing"), None);
    // The backslash is no part of an identifier (§5.6.1).
    let escaped = get(&lookup, r"top.\esc.net ");
    assert_eq!(lookup.name(escaped).as_deref(), Ok("esc.net"));
}

#[test]
fn iteration_selects_scope_members_in_a_stable_order() {
    let first = design(HIERARCHY);
    let second = design(HIERARCHY);
    let lookup = Lookup::new(&first);
    let top = Some(get(&lookup, "top"));
    let of = |relation| names(&lookup, top, relation);
    let module = Relation::Type(ObjectType::Module);

    assert_eq!(names(&lookup, None, module), ["top"]);
    assert_eq!(names(&lookup, None, Relation::Instance), ["top"]);
    assert_eq!(of(module), ["u[0]", "u[1]", "esc.inst"]);
    assert_eq!(of(Relation::Instance), of(module));
    assert_eq!(
        of(Relation::Type(ObjectType::GenScope)),
        ["g[0]", "g[1]", "genblk2", "named"]
    );
    // Neither the named block of statements nor the function is a scope the
    // lookup types, so neither is iterated.
    assert_eq!(
        of(Relation::InternalScope),
        ["u[0]", "u[1]", "esc.inst", "g[0]", "g[1]", "genblk2", "named"]
    );
    assert_eq!(of(Relation::Type(ObjectType::Parameter)), ["P", "Q"]);
    assert_eq!(of(Relation::Type(ObjectType::Net)), ["n", "esc.net"]);
    assert_eq!(of(Relation::Variables), ["s"]);
    assert_eq!(lookup.iterate(top, Relation::Primitive).len(), 2);
    assert_eq!(of(Relation::Type(ObjectType::Gate)), ["g1"]);

    let block = Some(get(&lookup, "top.g[1]"));
    assert_eq!(names(&lookup, block, module), ["inner"]);
    assert_eq!(
        names(&lookup, block, Relation::Type(ObjectType::Parameter)),
        ["j"]
    );

    let mut none = lookup.iterate(top, Relation::Type(ObjectType::RealVar));
    assert_eq!((none.len(), none.next()), (0, None));
    let mut two = lookup.iterate(top, Relation::Type(ObjectType::Parameter));
    assert!(two.next().is_some() && two.next().is_some());
    assert_eq!((two.next(), two.next()), (None, None));
    assert_eq!(
        lookup
            .iterate(None, Relation::Type(ObjectType::Parameter))
            .len(),
        0
    );

    let again = Lookup::new(&second);
    let relations = ObjectType::ALL.map(Relation::Type).into_iter().chain([
        Relation::Instance,
        Relation::InternalScope,
        Relation::Variables,
        Relation::Primitive,
    ]);
    for relation in relations {
        assert_eq!(
            of(relation),
            names(&again, again.find(None, "top"), relation),
            "{relation:?}"
        );
    }
}

const TYPES: &str = r#"
`timescale 1ns/1ns
interface bus; logic req; endinterface
module top;
    reg r;
    logic [3:0][7:0] pk;
    bit [-1:-4] b;
    integer i;
    int k;
    byte by_;
    shortint si;
    longint li;
    real re;
    string st;
    time t;
    shortreal sr;
    event e;
    reg [7:0] mem [2:5];
    wire [1:0] na [1:0][0:2];
    bus intf();
    parameter [-4:3] P = 1;
    specify specparam sp = 1; endspecify
    initial begin : blk end
    if (1) begin : gen end
endmodule
"#;

#[test]
fn types_and_properties_follow_the_declarations() {
    use ObjectType::*;
    use Unavailable::{Inapplicable, Unsupported};
    let design = elaborated(TYPES, &["interface declaration (IEEE 1800 clause 25)"]);
    let lookup = Lookup::new(&design);
    // (name, type, size, vector, signed)
    let rows = [
        ("r", Reg, Ok(1), false, false),
        ("pk", Reg, Ok(32), true, false),
        ("b", BitVar, Ok(4), true, false),
        ("i", IntegerVar, Ok(32), true, true),
        ("k", IntVar, Ok(32), true, true),
        ("by_", ByteVar, Ok(8), true, true),
        ("si", ShortIntVar, Ok(16), true, true),
        ("li", LongIntVar, Ok(64), true, true),
        // §37.17 leaves the size of a real variable undefined; Icarus says 1.
        ("re", RealVar, Err(Inapplicable), false, false),
        ("st", StringVar, Err(Unsupported), false, false),
        // An array has the size of its elements, and is a vector when its
        // element is (§37.16 detail 25); Icarus says it is not.
        ("mem", RegArray, Ok(4), true, false),
        ("na", NetArray, Ok(6), true, false),
        ("P", Parameter, Ok(8), true, false),
    ];
    for (name, kind, size, vector, signed) in rows {
        let found = get(&lookup, &format!("top.{name}"));
        assert_eq!(lookup.object_type(found), Ok(kind), "{name}");
        assert_eq!(lookup.size(found), size, "{name}");
        assert_eq!(lookup.is_vector(found), Ok(vector), "{name}");
        assert_eq!(lookup.is_signed(found), Ok(signed), "{name}");
    }
    for name in ["t", "sr", "e", "sp", "blk"] {
        let found = get(&lookup, &format!("top.{name}"));
        assert_eq!(lookup.object_type(found), Err(Unsupported), "{name}");
    }

    let interface = get(&lookup, "top.intf");
    assert_eq!(lookup.object_type(interface), Ok(Interface));
    assert_eq!(lookup.def_name(interface).as_deref(), Ok("bus"));
    assert_eq!(
        names(&lookup, Some(interface), Relation::Variables),
        ["req"]
    );
    let top = get(&lookup, "top");
    assert_eq!(lookup.def_name(top).as_deref(), Ok("top"));
    assert_eq!(lookup.size(top), Err(Inapplicable));
    assert_eq!(lookup.is_vector(top), Err(Inapplicable));
    assert_eq!(lookup.bounds(top), Err(Inapplicable));
    let r = get(&lookup, "top.r");
    assert_eq!(lookup.def_name(r), Err(Inapplicable));
    assert_eq!(lookup.bounds(r), Err(Inapplicable));
    assert!(ranges(&lookup, r).is_empty());

    let dims = |name: &str| ranges(&lookup, get(&lookup, &format!("top.{name}")));
    let bounds = |name: &str| lookup.bounds(get(&lookup, &format!("top.{name}")));
    assert_eq!(dims("b"), [Dim::new(-1, -4)]);
    assert_eq!(bounds("b"), Ok(Dim::new(-1, -4)));
    assert_eq!(dims("P"), [Dim::new(-4, 3)]);
    assert_eq!(dims("pk"), [Dim::new(3, 0), Dim::new(7, 0)]);
    assert_eq!(bounds("pk"), Ok(Dim::new(3, 0)));
    assert_eq!(dims("mem"), [Dim::new(2, 5)]);
    assert_eq!(bounds("mem"), Ok(Dim::new(2, 5)));
    assert_eq!(dims("na"), [Dim::new(1, 0), Dim::new(0, 2)]);
    // An integer declares no range and has the bounds of its bits.
    assert!(dims("i").is_empty());
    assert_eq!(bounds("i"), Ok(Dim::new(31, 0)));
}

#[test]
fn precision_is_the_finest_the_sources_declare() {
    let precision = |text: &str| Lookup::new(&design(text)).time_precision();
    let mixed = "`timescale 1us/10ns\nmodule a; endmodule\n\
                 `timescale 1ns/100fs\nmodule b; endmodule\n\
                 `timescale 1ms/1us\nmodule top; a a_(); b b_(); endmodule\n";
    assert_eq!(precision(mixed), -13);
    let tens = "`timescale 1us/10ns\nmodule top; endmodule\n";
    assert_eq!(precision(tens), -8);
    // A declaration no instance keeps counts too (§3.14.3).
    let unit = "timeunit 1ns/1fs;\nmodule top; timeunit 1ns/1ns; endmodule\n";
    assert_eq!(precision(unit), -15);
    let top = design(unit);
    assert_eq!(
        top.instances()[0]
            .time_scale
            .unwrap()
            .precision
            .femtoseconds(),
        1_000_000
    );
    let unused = "`timescale 1ns/1fs\n`timescale 1ns/1ns\nmodule top; endmodule\n";
    assert_eq!(precision(unused), -15);
    // With no time scale anywhere, the default of the implementation.
    assert_eq!(precision("module top; endmodule\n"), -12);
}

/// The static call kinds of `tools/vpi-trace/data/first-bench-calls.txt`,
/// over the design of that bench.
#[test]
fn the_first_bench_design_answers_its_static_calls() {
    let design = design(&read("tools/vpi-trace/first-bench/sample_dut.v"));
    let lookup = Lookup::new(&design);
    assert_eq!(lookup.time_precision(), -12);

    let module = Relation::Type(ObjectType::Module);
    assert_eq!(names(&lookup, None, Relation::Instance), ["sample_dut"]);
    assert_eq!(names(&lookup, None, module), ["sample_dut"]);
    let top = get(&lookup, "sample_dut");
    assert_eq!(lookup.full_name(top).as_deref(), Ok("sample_dut"));
    assert_eq!(lookup.object_type(top).map(ObjectType::number), Ok(32));
    let parameter = Relation::Type(ObjectType::Parameter);
    assert_eq!(lookup.iterate(Some(top), parameter).len(), 0);

    // `data_out` is a `reg`; the others are nets. Verilator reports all four
    // as `vpiReg`, as its `--public-flat-rw` makes them variables.
    for (name, kind, size, vector, direction) in [
        ("clk", ObjectType::Net, 1, false, Direction::Input),
        ("rst_n", ObjectType::Net, 1, false, Direction::Input),
        ("data_in", ObjectType::Net, 4, true, Direction::Input),
        ("data_out", ObjectType::Reg, 8, true, Direction::Output),
    ] {
        let path = format!("sample_dut.{name}");
        let port = get(&lookup, &path);
        assert_eq!(lookup.object_type(port), Ok(kind), "{name}");
        assert_eq!(lookup.size(port), Ok(size), "{name}");
        assert_eq!(lookup.is_vector(port), Ok(vector), "{name}");
        assert_eq!(lookup.is_signed(port), Ok(false), "{name}");
        assert_eq!(lookup.name(port).as_deref(), Ok(name));
        assert_eq!(lookup.full_name(port), Ok(path));
        assert_eq!(lookup.port_direction(port), Some(direction), "{name}");
    }
    for (name, bounds) in [("data_in", Dim::new(3, 0)), ("data_out", Dim::new(7, 0))] {
        let port = get(&lookup, &format!("sample_dut.{name}"));
        assert_eq!(ranges(&lookup, port), [bounds]);
        assert_eq!(lookup.bounds(port), Ok(bounds));
    }
}

#[test]
fn every_reported_type_is_in_the_table_of_the_vpi_document() {
    let listed: Vec<String> = code_tables(&read("docs/vpi.md"))
        .into_iter()
        .flat_map(|table| table.rows)
        .filter_map(|cells| cells.get(1).cloned())
        .collect();
    for kind in ObjectType::ALL {
        // The handle of a dimension is no object of the design.
        if kind != ObjectType::Range {
            let cell = format!("`{}`", kind.name());
            assert!(listed.contains(&cell), "{} is not listed", kind.name());
        }
    }
}

#[test]
fn a_net_is_reported_by_its_data_type() {
    use ObjectType::*;
    let design = design(
        "module top; wire real analog; wire int count; wire integer i; wire byte b; \
         wire shortint s; wire longint l; wire logic [1:0] v; wire bit two; \
         endmodule\n",
    );
    let lookup = Lookup::new(&design);
    let top = Some(get(&lookup, "top"));
    for (name, kind) in [
        ("analog", RealNet),
        ("count", IntNet),
        ("i", IntegerNet),
        ("b", ByteNet),
        ("s", ShortIntNet),
        ("l", LongIntNet),
        ("v", Net),
    ] {
        let found = get(&lookup, &format!("top.{name}"));
        assert_eq!(lookup.object_type(found), Ok(kind), "{name}");
        assert_eq!(names(&lookup, top, Relation::Type(kind)), [name]);
    }
    let two = get(&lookup, "top.two");
    assert_eq!(lookup.object_type(two), Err(Unavailable::Unsupported));
}

#[test]
fn a_type_parameter_is_no_value_parameter() {
    let design = design("module top #(parameter type T = int, parameter W = 4) (); endmodule\n");
    let lookup = Lookup::new(&design);
    let top = Some(get(&lookup, "top"));
    let parameter = Relation::Type(ObjectType::Parameter);
    assert_eq!(names(&lookup, top, parameter), ["W"]);
    let t = get(&lookup, "top.T");
    assert_eq!(lookup.object_type(t), Err(Unavailable::Unsupported));
    assert_eq!(lookup.size(t), Err(Unavailable::Unsupported));
}

#[test]
fn lookup_starts_in_a_block_without_a_name() {
    let design = design(
        "module top; initial begin int n; begin : child int member; end end \
         initial begin int n; begin : child int member; end end endmodule\n",
    );
    let anonymous: Vec<_> = (0..design.scopes().len() as u32)
        .map(iapyx::design::ScopeId::from)
        .filter(|&id| design.scope(id).name.is_empty())
        .collect();
    assert_eq!(anonymous.len(), 2);
    let lookup = Lookup::new(&design);
    for (id, child) in anonymous
        .into_iter()
        .zip(["top.child", "top.unnamedblk2.child"])
    {
        let from = Some(Handle::Scope(id));
        let n = lookup.find(from, "n").unwrap();
        assert!(lookup.full_name(n).unwrap().ends_with(".n"));
        assert_eq!(lookup.find(from, "child"), Some(get(&lookup, child)));
        let member = get(&lookup, &format!("{child}.member"));
        assert_eq!(lookup.find(from, "child.member"), Some(member));
        assert_eq!(lookup.find(from, "missing"), None);
    }
}
