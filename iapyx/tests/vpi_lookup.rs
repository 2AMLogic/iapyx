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

const SELECTS: &str = r"
module leaf; wire [1:0] w; reg [7:0] m [0:1]; endmodule
module top;
    reg [7:0] mem [0:3];
    reg signed [1:0] grid [1:2][0:3];
    reg flags [3:0];
    reg cells [0:1][1:0];
    reg [7:0] mixed [-2:2];
    reg [7:0] bus;
    reg [0:7] asc;
    reg signed [-2:2] neg;
    logic signed [3:0][0:7] pk;
    reg one [3:3];
    reg [0:0] narrow;
    reg scalar;
    reg \esc.mem [0:1];
    bit [3:0] two [2];
    int words [0:1];
    real reals [0:1];
    time times [0:1];
    wire [7:0] wbus;
    wire [0:7] wasc;
    wire signed [7:4] wmem [1:0][0:1];
    wire int count [0:1];
    parameter [7:0] P = 1;
    event events [0:1];
    leaf u[1:0] ();
    genvar j;
    for (j = 0; j < 2; j = j + 1) begin : g
        leaf inner ();
    end
endmodule
";

/// Every selection of the unpacked and packed dimensions below `handle`.
fn selections(lookup: &Lookup, handle: Handle, found: &mut Vec<Handle>) {
    for index in -10..=70 {
        if let Some(selected) = lookup.index(handle, index) {
            found.push(selected);
            selections(lookup, selected, found);
        }
    }
}

#[test]
fn indices_consume_one_dimension_and_their_names_read_back() {
    let design = design(SELECTS);
    let lookup = Lookup::new(&design);
    let top = get(&lookup, "top");
    // (object, how many selections lie below it)
    for (name, count) in [
        ("mem", 4 + 4 * 8),
        ("grid", 2 + 8 + 16),
        ("flags", 4),
        ("cells", 2 + 4),
        ("mixed", 5 + 40),
        ("bus", 8),
        ("asc", 8),
        ("neg", 5),
        ("pk", 4 + 32),
        ("one", 1),
        ("narrow", 1),
        ("scalar", 0),
        ("P", 0),
        ("events", 0),
        ("two", 2 + 8),
        ("words", 2 + 64),
        ("reals", 2),
        ("wbus", 8),
        ("wmem", 2 + 4 + 16),
    ] {
        let object = get(&lookup, &format!("top.{name}"));
        let mut found = Vec::new();
        selections(&lookup, object, &mut found);
        assert_eq!(found.len(), count, "{name}");
        for selected in found {
            let full = lookup.full_name(selected).unwrap();
            assert_eq!(lookup.find(None, &full), Some(selected), "{full}");
            let relative = &full["top.".len()..];
            assert_eq!(lookup.find(Some(top), relative), Some(selected), "{full}");
            assert_eq!(lookup.name(selected).as_deref(), Ok(relative));
        }
    }
    for (path, indices) in [
        ("mem", &[3][..]),
        ("grid", &[1, 2]),
        ("grid", &[2, 3, 0]),
        ("bus", &[7]),
        ("mixed", &[-2, 5]),
        ("pk", &[3, 0]),
    ] {
        let object = get(&lookup, &format!("top.{path}"));
        let mut step = object;
        let mut name = format!("top.{path}");
        for &index in indices {
            step = lookup.index(step, index).unwrap();
            name.push_str(&format!("[{index}]"));
        }
        assert_eq!(lookup.multi_index(object, indices), Some(step), "{name}");
        assert_eq!(get(&lookup, &name), step, "{name}");
    }
    let mem = get(&lookup, "top.mem");
    assert_eq!(lookup.multi_index(mem, &[]), None);
    assert_eq!(lookup.multi_index(mem, &[3, 0, 0]), None);
    assert_eq!(lookup.multi_index(mem, &[4, 0]), None);
    assert_eq!(lookup.index(top, 0), None);
    let range = lookup.iterate(Some(mem), Relation::Range).next().unwrap();
    assert_eq!(lookup.index(range, 0), None);
    assert_eq!(
        get(&lookup, "top.mem [ 3 ] [ 7 ]"),
        get(&lookup, "top.mem[3][7]")
    );

    // The indices of instances and generate blocks stay part of the path.
    for path in [
        "top.u[1].w[0]",
        "top.u[0].m[1][7]",
        "top.g[1].inner.w[1]",
        "top.g[0].inner.m[0]",
        r"top.\esc.mem [1]",
    ] {
        let found = get(&lookup, path);
        assert_eq!(lookup.full_name(found).as_deref(), Ok(path));
        assert_eq!(lookup.find(Some(top), &path["top.".len()..]), Some(found));
    }
    let block = get(&lookup, "top.g[1]");
    assert_eq!(
        lookup.find(Some(block), "inner.w[1]"),
        lookup.find(None, "top.g[1].inner.w[1]")
    );
    let escaped = get(&lookup, r"top.\esc.mem [1]");
    assert_eq!(lookup.name(escaped).as_deref(), Ok("esc.mem[1]"));
}

#[test]
fn indices_out_of_bounds_and_malformed_names_find_nothing() {
    let design = design(SELECTS);
    let lookup = Lookup::new(&design);
    // (object, smallest index, largest) of the leftmost dimension.
    for (name, low, high) in [
        ("mem", 0, 3),
        ("grid", 1, 2),
        ("flags", 0, 3),
        ("mixed", -2, 2),
        ("bus", 0, 7),
        ("asc", 0, 7),
        ("neg", -2, 2),
        ("one", 3, 3),
    ] {
        let object = get(&lookup, &format!("top.{name}"));
        for (index, inside) in [
            (low, true),
            (high, true),
            (low - 1, false),
            (high + 1, false),
        ] {
            assert_eq!(
                lookup.index(object, index).is_some(),
                inside,
                "{name} {index}"
            );
            let path = format!("top.{name}[{index}]");
            assert_eq!(lookup.find(None, &path).is_some(), inside, "{path}");
        }
        assert_eq!(lookup.index(object, i64::MIN), None);
        assert_eq!(lookup.index(object, i64::MAX), None);
    }
    for path in [
        "top.scalar[0]",
        "top.P[0]",
        "top.events[0]",
        "top.reals[0][0]",
        "top.nothing[0]",
        "top.u[2].w[0]",
        "top.g[2].inner.w[0]",
        "top.mem[3][8]",
        "top.mem[3][7][0]",
        "top.mem[]",
        "top.mem[3",
        "top.mem3]",
        "top.mem[3]]",
        "top.mem[[3]",
        "top.mem[+3]",
        "top.mem[3.0]",
        "top.mem[a]",
        "top.mem[1+2]",
        "top.mem[3]x",
        "top.mem[3].x",
        "top.mem[3].",
        "top.mem[99999999999999999999]",
        "top.bus[5:2][3]",
        "top.bus[5:2:1]",
        "top.bus[5:]",
        "top.bus[7-:4]",
        "[0]",
        r"top.\esc.mem[1]",
    ] {
        assert_eq!(lookup.find(None, path), None, "{path}");
    }
}

#[test]
fn part_selects_run_in_the_direction_of_their_dimension() {
    let design = design(SELECTS);
    let lookup = Lookup::new(&design);
    let top = get(&lookup, "top");
    // (name, width)
    for (name, width) in [
        ("bus[5:2]", 4),
        ("bus[7:0]", 8),
        ("bus[3:3]", 1),
        ("wbus[5:2]", 4),
        ("asc[2:5]", 4),
        ("wasc[0:7]", 8),
        ("neg[-1:1]", 3),
        ("mem[1][5:2]", 4),
        ("words[1][15:0]", 16),
        ("pk[2:1]", 16),
        ("pk[2][1:3]", 3),
    ] {
        let path = format!("top.{name}");
        let part = get(&lookup, &path);
        assert_eq!(lookup.find(Some(top), name), Some(part), "{name}");
        assert_eq!(lookup.object_type(part), Ok(ObjectType::PartSelect));
        assert_eq!(lookup.size(part), Ok(width), "{name}");
        assert_eq!(lookup.is_vector(part), Ok(true), "{name}");
        assert_eq!(lookup.is_signed(part), Ok(false), "{name}");
        assert_eq!(lookup.name(part).as_deref(), Ok(name));
        assert_eq!(lookup.full_name(part), Ok(path));
        assert!(ranges(&lookup, part).is_empty(), "{name}");
        assert_eq!(lookup.index(part, 2), None, "{name}");
        // What the part is selected from is its parent (§37.59 detail 10).
        let parent = lookup.parent(part).unwrap();
        let from = &name[..name.rfind('[').unwrap()];
        assert_eq!(lookup.name(parent).as_deref(), Ok(from), "{name}");
    }
    let bounds = |name: &str| lookup.bounds(get(&lookup, &format!("top.{name}")));
    assert_eq!(bounds("bus[5:2]"), Ok(Dim::new(5, 2)));
    assert_eq!(bounds("asc[2:5]"), Ok(Dim::new(2, 5)));
    for name in [
        "bus[2:5]",
        "asc[5:2]",
        "bus[8:2]",
        "bus[5:-1]",
        "asc[-1:3]",
        "asc[5:8]",
        "neg[1:-1]",
        "neg[-3:0]",
        "neg[0:3]",
        "mem[1:0]",
        "grid[1][0:1]",
        "scalar[0:0]",
        "P[3:0]",
        "reals[0][1:0]",
        "mem[1][2][0:0]",
    ] {
        assert_eq!(lookup.find(None, &format!("top.{name}")), None, "{name}");
    }
}

/// Name, type, size, vector, signed, parent and ranges.
type Row<'a> = (&'a str, ObjectType, u64, bool, bool, &'a str, &'a [Dim]);

#[test]
fn selections_report_types_properties_parents_and_ranges() {
    use ObjectType::*;
    use Unavailable::{Inapplicable, Unsupported};
    let design = design(SELECTS);
    let lookup = Lookup::new(&design);
    let d = Dim::new;
    // (name, type, size, vector, signed, parent, ranges)
    let rows: &[Row] = &[
        ("mem[3]", Reg, 8, true, false, "mem", &[d(7, 0)]),
        ("mem[3][7]", RegBit, 1, false, false, "mem[3]", &[]),
        ("grid[1]", RegArray, 4, true, true, "grid", &[d(0, 3)]),
        ("grid[1][2]", Reg, 2, true, true, "grid", &[d(1, 0)]),
        ("grid[1][2][0]", RegBit, 1, false, false, "grid[1][2]", &[]),
        ("flags[3]", Reg, 1, false, false, "flags", &[]),
        ("cells[1]", RegArray, 2, false, false, "cells", &[d(1, 0)]),
        ("cells[1][0]", Reg, 1, false, false, "cells", &[]),
        ("bus[7]", RegBit, 1, false, false, "bus", &[]),
        ("neg[-2]", RegBit, 1, false, false, "neg", &[]),
        ("pk[3]", Reg, 8, true, false, "pk", &[d(0, 7)]),
        ("pk[3][0]", RegBit, 1, false, false, "pk", &[]),
        ("two[1]", BitVar, 4, true, false, "two", &[d(3, 0)]),
        ("two[1][0]", RegBit, 1, false, false, "two[1]", &[]),
        // The bits of an integer type are no declared range.
        ("words[1]", IntVar, 32, true, true, "words", &[]),
        ("words[1][31]", RegBit, 1, false, false, "words[1]", &[]),
        ("wbus[7]", NetBit, 1, false, false, "wbus", &[]),
        ("wmem[1]", NetArray, 2, true, true, "wmem", &[d(0, 1)]),
        ("wmem[1][0]", Net, 4, true, true, "wmem", &[d(7, 4)]),
        ("wmem[1][0][4]", NetBit, 1, false, false, "wmem[1][0]", &[]),
        ("count[1]", IntNet, 32, true, true, "count", &[]),
    ];
    for &(name, kind, size, vector, signed, parent, dims) in rows {
        let path = format!("top.{name}");
        let found = get(&lookup, &path);
        assert_eq!(lookup.object_type(found), Ok(kind), "{name}");
        assert_eq!(lookup.size(found), Ok(size), "{name}");
        assert_eq!(lookup.is_vector(found), Ok(vector), "{name}");
        assert_eq!(lookup.is_signed(found), Ok(signed), "{name}");
        assert_eq!(lookup.name(found).as_deref(), Ok(name));
        assert_eq!(lookup.full_name(found), Ok(path));
        assert_eq!(
            lookup.parent(found),
            Some(get(&lookup, &format!("top.{parent}"))),
            "{name}"
        );
        assert_eq!(ranges(&lookup, found), dims, "{name}");
        assert_eq!(lookup.port_direction(found), None);
    }

    let bounds = |name: &str| lookup.bounds(get(&lookup, &format!("top.{name}")));
    assert_eq!(bounds("grid[1]"), Ok(d(0, 3)));
    assert_eq!(bounds("mem[3]"), Ok(d(7, 0)));
    assert_eq!(bounds("words[1]"), Ok(d(31, 0)));
    assert_eq!(bounds("mem[3][0]"), Err(Inapplicable));
    assert_eq!(bounds("flags[0]"), Err(Inapplicable));

    let real = get(&lookup, "top.reals[1]");
    assert_eq!(lookup.object_type(real), Ok(RealVar));
    assert_eq!(lookup.size(real), Err(Inapplicable));
    assert_eq!(lookup.is_vector(real), Ok(false));
    let time = get(&lookup, "top.times[1]");
    assert_eq!(lookup.object_type(time), Err(Unsupported));
    assert_eq!(lookup.size(time), Ok(64));

    let mem = get(&lookup, "top.mem");
    assert_eq!(lookup.parent(mem), None);
    assert_eq!(lookup.parent(get(&lookup, "top")), None);
}
