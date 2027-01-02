//! The SDF annotator: each matching rule with the clause it comes from, the
//! entries that match nothing, the four corpus designs against a count made
//! from the files by hand, and the delays of single cells against the times
//! Icarus Verilog shows for the same netlist and SDF.

use std::path::PathBuf;
use std::process::Command;

use iapyx::design::{Found, InstanceId, PathId, TimingCheckId};
use iapyx::elab::{elaborate_for_sdf, SdfElaboration, SourceFile};
use iapyx::sdf::{annotate, read, Corner, SdfFile, Transition};

#[path = "differential_common/mod.rs"]
mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

use differential_common::references;
use oracle_scratch::Scratch;

const T: usize = Transition::ZeroToOne as usize;
const F: usize = Transition::OneToZero as usize;

fn design(text: &str) -> SdfElaboration {
    let parse = iapyx_syntax::parse(text);
    assert!(parse.is_ok(), "{}", parse.render("t.v"));
    let elaborated = elaborate_for_sdf(vec![SourceFile::new("t.v", parse)], None);
    assert!(!elaborated.has_errors(), "{}", elaborated.render());
    elaborated
}

fn read_clean(text: &str) -> SdfFile {
    let (file, diagnostics) = read(text);
    assert_eq!(diagnostics, [], "{text}");
    file
}

fn instance(input: &SdfElaboration, path: &str) -> InstanceId {
    let design = &input.design;
    match design.find(path) {
        Some(Found::Instance(instance)) => instance,
        _ => panic!("no instance {path}"),
    }
}

fn path(input: &SdfElaboration, instance: InstanceId, text: &str) -> PathId {
    let design = &input.design;
    design
        .paths_of(instance)
        .find(|id| design.path_text(*id).starts_with(text))
        .unwrap_or_else(|| panic!("no path {text}"))
}

fn check(input: &SdfElaboration, instance: InstanceId, text: &str) -> TimingCheckId {
    let design = &input.design;
    design
        .timing_checks_of(instance)
        .find(|id| design.timing_check_text(*id).starts_with(text))
        .unwrap_or_else(|| panic!("no check {text}"))
}

/// The instance `top.u` of the FLOP design.
const U: &str = "(CELLTYPE \"dffc\") (INSTANCE u)";
/// The instance `top.u` of the `gate` designs.
const GATE_U: &str = "(CELLTYPE \"gate\") (INSTANCE u)";
/// Every instance of `gate` below the root.
const EVERY_GATE: &str = "(CELLTYPE \"gate\") (INSTANCE *)";

/// A file of one cell with the delay and timing check sections given, lines
/// 3 and 4 holding them.
fn file(cell: &str, delays: &str, checks: &str) -> SdfFile {
    read_clean(&format!(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
         (CELL {cell}\n\
         (DELAY (ABSOLUTE {delays}))\n\
         (TIMINGCHECK {checks})))\n"
    ))
}

fn warnings(found: &iapyx::sdf::Annotation) -> Vec<(usize, String)> {
    found
        .warnings
        .iter()
        .map(|warning| (warning.position.line, warning.message.clone()))
        .collect()
}

const FLOP: &str = "`timescale 1ps/1ps
module dffc (output reg q, input wire d, input wire clk, input wire en, input wire rst, input wire sel);
    always @(posedge clk or negedge rst) if (!rst) q <= 1'b0; else q <= d;
    specify
        if (en) (posedge clk => (q +: d)) = (1, 2);
        if (sel) (rst => q) = (3, 4);
        ifnone (rst => q) = (5, 6);
        (d => q) = (7, 8);
        $setup(d, posedge clk, 9);
        $hold(posedge clk, d, 10);
        $width(posedge clk, 11);
    endspecify
endmodule
module top;
    reg d, clk, en, rst, sel;
    wire q;
    dffc u (.q(q), .d(d), .clk(clk), .en(en), .rst(rst), .sel(sel));
endmodule
";

/// SDF 3.0 §3-19, §3-20; IEEE 1364-2001 §16.2.1, Table 62: an `IOPATH`
/// matches by ports, edge and condition.
#[test]
fn an_iopath_matches_by_ports_edge_and_condition() {
    let design = design(FLOP);
    let top = instance(&design, "top");
    let u = instance(&design, "top.u");
    let conditional = path(&design, u, "if (en)");
    let selected = path(&design, u, "if (sel)");
    let ifnone = path(&design, u, "ifnone");
    let simple = path(&design, u, "(d => q)");

    // Without a `COND`, the entry annotates every path between the ports,
    // the conditional ones too (SDF 3.0 §3-19).
    let found = annotate(
        &design,
        &file(U, "(IOPATH clk q (10) (20)) (IOPATH rst q (30) (40))", ""),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(found.counts.iopath, 2);
    assert_eq!(
        (
            found.path(conditional).delay[T],
            found.path(conditional).delay[F]
        ),
        (Some(10_000), Some(20_000))
    );
    for id in [selected, ifnone] {
        assert_eq!(
            (found.path(id).delay[T], found.path(id).delay[F]),
            (Some(30_000), Some(40_000))
        );
    }
    assert_eq!(found.path(simple).delay[T], Some(7_000));

    // A `COND` annotates the `if` path of the same expression, and a
    // `CONDELSE` the `ifnone` path (SDF 3.0 §3-20).
    let found = annotate(
        &design,
        &file(U,
            "(COND en (IOPATH (posedge clk) q (11) (21))) (COND sel (IOPATH rst q (13) (23))) (CONDELSE (IOPATH rst q (12) (22)))",
            "",
        ),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(found.path(conditional).delay[T], Some(11_000));
    assert_eq!(found.path(selected).delay[T], Some(13_000));
    assert_eq!(found.path(ifnone).delay[T], Some(12_000));
    assert_eq!(found.path(simple).delay[T], Some(7_000));

    // An edge on the entry must be the path's own: a `negedge` entry
    // matches no `posedge` path, and an entry with an edge matches no
    // simple path (SDF 3.0 §3-19, §3-28). Each warns with its line.
    let found = annotate(
        &design,
        &file(
            U,
            "(IOPATH (negedge clk) q (13) (23))\n  (IOPATH (posedge d) q (14) (24))",
            "",
        ),
        top,
        Corner::Typ,
    );
    assert_eq!(found.counts.iopath, 0);
    let found_warnings = warnings(&found);
    assert_eq!(found_warnings.len(), 2);
    assert_eq!(found_warnings[0].0, 3);
    assert!(
        found_warnings[0].1.contains("negedge clk -> q"),
        "{found_warnings:?}"
    );
    assert_eq!(found_warnings[1].0, 4);
    assert_eq!(found.path(conditional).delay[T], Some(1_000));
    assert_eq!(found.path(simple).delay[T], Some(7_000));

    // Without an edge, the entry matches an edge-sensitive path of any edge.
    let found = annotate(
        &design,
        &file(U, "(IOPATH clk q (15) (25))", ""),
        top,
        Corner::Typ,
    );
    assert_eq!(found.path(conditional).delay[T], Some(15_000));
}

/// SDF 3.0 §3-15: `ABSOLUTE` replaces and `INCREMENT` adds; §3-17, §3-18: a
/// null slot, or a null member of a triple, changes nothing.
#[test]
fn absolute_replaces_increment_adds_and_a_null_slot_keeps_the_old_value() {
    let design = design(FLOP);
    let top = instance(&design, "top");
    let u = instance(&design, "top.u");
    let simple = path(&design, u, "(d => q)");
    let found = annotate(
        &design,
        &file(U, "(IOPATH d q (10) ()) (IOPATH d q () (::25))", ""),
        top,
        Corner::Max,
    );
    // A file that mixes single values with triples is reported once, at
    // the first value of the later kind (SDF 3.0 §3-18).
    assert_eq!(
        warnings(&found),
        [(
            3,
            "the file mixes single values with min:typ:max triples".to_owned()
        )]
    );
    // `(10)` sets both transitions; `()` sets none; `(::25)` sets the
    // maximum of the fall alone.
    assert_eq!(found.path(simple).delay[T], Some(10_000));
    assert_eq!(found.path(simple).delay[F], Some(25_000));

    let both = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
         (CELL (CELLTYPE \"dffc\") (INSTANCE u)\n\
         (DELAY (ABSOLUTE (IOPATH d q (10) (20))) (INCREMENT (IOPATH d q (1) (2))))))\n",
    );
    let found = annotate(&design, &both, top, Corner::Typ);
    assert_eq!(found.warnings, []);
    assert_eq!(found.path(simple).delay[T], Some(11_000));
    assert_eq!(found.path(simple).delay[F], Some(22_000));
    // A value the file does not mention keeps what the design gives it,
    // read in the module's time unit: `(5, 6)` of the `ifnone` path in ps.
    let ifnone = path(&design, u, "ifnone");
    assert_eq!(found.path(ifnone).delay[T], Some(5_000));
    assert_eq!(found.path(ifnone).delay[F], Some(6_000));
}

/// SDF 3.0 §3-17: one, two, three, six and twelve values over the twelve
/// transitions; IEEE 1800 §30.5.1, Table 30-2, for the values the design
/// declares.
#[test]
fn value_lists_expand_by_the_tables_of_the_standards() {
    use Transition::*;
    let design = design("`timescale 1ns/1ns\nmodule gate (output wire y, input wire a);\n    assign y = a;\n    specify (a => y) = (1); endspecify\nendmodule\nmodule top; wire y, a; gate u (.y(y), .a(a)); endmodule\n");
    let top = instance(&design, "top");
    let id = path(&design, instance(&design, "top.u"), "(a => y)");
    // One value of the design covers every transition (Table 30-2), in ns.
    let found = annotate(&design, &file(GATE_U, "", ""), top, Corner::Typ);
    assert_eq!(found.path(id).delay, [Some(1_000_000); 12]);

    // Two SDF values: rising for every transition to a known non-zero state
    // or out of zero, falling for the others (SDF 3.0 §3-17).
    let found = annotate(
        &design,
        &file(GATE_U, "(IOPATH a y (2) (3))", ""),
        top,
        Corner::Typ,
    );
    let delay = found.path(id).delay;
    assert_eq!(delay[ZeroToOne as usize], Some(2_000));
    assert_eq!(delay[OneToZero as usize], Some(3_000));
    assert_eq!(delay[ZeroToZ as usize], Some(2_000));
    assert_eq!(delay[ZToOne as usize], Some(2_000));
    assert_eq!(delay[OneToZ as usize], Some(3_000));
    assert_eq!(delay[ZToZero as usize], Some(3_000));
    assert_eq!(delay[ZeroToX as usize], Some(2_000));
    assert_eq!(delay[XToZ as usize], Some(3_000));
    assert_eq!(delay[ZToX as usize], Some(2_000));

    // The greater and the lesser, whichever of the two comes first.
    let found = annotate(
        &design,
        &file(GATE_U, "(IOPATH a y (3) (2))", ""),
        top,
        Corner::Typ,
    );
    assert_eq!(found.path(id).delay[XToZ as usize], Some(3_000));
    assert_eq!(found.path(id).delay[ZToX as usize], Some(2_000));

    // Three: the third is the transition to and from `z`, and `0 -> x`
    // takes the lesser of `0 -> z` and `0 -> 1`.
    let found = annotate(
        &design,
        &file(GATE_U, "(IOPATH a y (2) (3) (4))", ""),
        top,
        Corner::Typ,
    );
    let delay = found.path(id).delay;
    assert_eq!(delay[ZeroToZ as usize], Some(4_000));
    assert_eq!(delay[ZToOne as usize], Some(2_000));
    assert_eq!(delay[ZeroToX as usize], Some(2_000));
    assert_eq!(delay[OneToX as usize], Some(3_000));
    assert_eq!(delay[ZToX as usize], Some(2_000));

    // Six: `x -> 1` takes the larger of `0 -> 1` and `z -> 1`.
    let found = annotate(
        &design,
        &file(GATE_U, "(IOPATH a y (2) (3) (4) (5) (6) (7))", ""),
        top,
        Corner::Typ,
    );
    let delay = found.path(id).delay;
    assert_eq!(delay[XToOne as usize], Some(5_000));
    assert_eq!(delay[ZeroToX as usize], Some(2_000));
    assert_eq!(delay[XToZero as usize], Some(7_000));
    assert_eq!(delay[XToZ as usize], Some(6_000));
    assert_eq!(delay[ZToX as usize], Some(5_000));

    // Seven values are twelve with the last five left out (SDF 3.0 §3-18).
    let found = annotate(
        &design,
        &file(GATE_U, "(IOPATH a y (12) (11) (10) (9) (8) (7) (6))", ""),
        top,
        Corner::Typ,
    );
    let delay = found.path(id).delay;
    let expected: Vec<_> = (6..=12).rev().map(|value| Some(value * 1_000)).collect();
    assert_eq!(&delay[..7], &expected[..]);
    // The transitions left out keep what the design gives them.
    assert_eq!(&delay[7..], &[Some(1_000_000); 5]);

    // A triple gives the member of the corner (SDF 3.0 §3-18).
    for (corner, value) in [(Corner::Min, 2), (Corner::Typ, 3), (Corner::Max, 4)] {
        let found = annotate(
            &design,
            &file(GATE_U, "(IOPATH a y (2:3:4))", ""),
            top,
            corner,
        );
        assert_eq!(found.path(id).delay[T], Some(value * 1_000));
    }
}

/// IEEE 1800 §30.5.1, Table 30-2: the two, three, six and twelve values the
/// design declares, over the twelve transitions.
#[test]
fn design_value_lists_expand_by_table_30_2() {
    let expanded = |values: &str| {
        let design = design(&format!("`timescale 1ps/1ps\nmodule gate (output wire y, input wire a);\n    assign y = a;\n    specify (a => y) = ({values}); endspecify\nendmodule\nmodule top; wire y, a; gate u (.y(y), .a(a)); endmodule\n"));
        let id = path(&design, instance(&design, "top.u"), "(a => y)");
        let found = annotate(
            &design,
            &file(GATE_U, "", ""),
            instance(&design, "top"),
            Corner::Typ,
        );
        found
            .path(id)
            .delay
            .map(|delay| delay.expect("a delay") / 1_000)
    };
    // The order is that of `Transition`: 01, 10, 0z, z1, 1z, z0, 0x, x1,
    // 1x, x0, xz, zx. Rise above fall and below it, so that neither the
    // lesser nor the greater value passes for one of them.
    assert_eq!(expanded("3, 7"), [3, 7, 3, 3, 7, 7, 3, 3, 7, 7, 7, 3]);
    assert_eq!(expanded("7, 3"), [7, 3, 7, 7, 3, 3, 7, 7, 3, 3, 7, 3]);
    // The third value is the turn-off delay, of the transitions to `z`.
    assert_eq!(
        expanded("3, 7, 11"),
        [3, 7, 11, 3, 11, 7, 3, 3, 7, 7, 11, 3]
    );
    assert_eq!(
        expanded("2, 3, 4, 5, 6, 7"),
        [2, 3, 4, 5, 6, 7, 2, 5, 3, 7, 6, 5]
    );
    assert_eq!(
        expanded("13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2"),
        [13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2]
    );
}

/// IEEE 1800 §30.5.1: a negative delay the design declares is zero, in the
/// `x` delays derived from it and before an `INCREMENT` adds to it.
#[test]
fn a_negative_design_delay_is_zero() {
    use Transition::*;
    let design = design("`timescale 1ps/1ps\nmodule gate (output wire y, input wire a);\n    buf (y, a); specify (a => y) = (-3, 5); endspecify\nendmodule\nmodule top; wire y, a; gate u (.y(y), .a(a)); endmodule\n");
    let top = instance(&design, "top");
    let id = path(&design, instance(&design, "top.u"), "(a => y)");

    let found = annotate(&design, &file(GATE_U, "", ""), top, Corner::Typ);
    let delay = found.path(id).delay;
    assert_eq!(delay[ZeroToOne as usize], Some(0));
    assert_eq!(delay[OneToZero as usize], Some(5_000));
    assert_eq!(delay[ZeroToX as usize], Some(0));
    assert_eq!(delay[XToOne as usize], Some(0));
    assert_eq!(delay[OneToX as usize], Some(5_000));
    assert_eq!(delay[XToZero as usize], Some(5_000));

    let increment = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
         (CELL (CELLTYPE \"gate\") (INSTANCE u)\n\
         (DELAY (INCREMENT (IOPATH a y (5) (5))))))\n",
    );
    let found = annotate(&design, &increment, top, Corner::Typ);
    let delay = found.path(id).delay;
    assert_eq!(delay[ZeroToOne as usize], Some(5_000));
    assert_eq!(delay[OneToZero as usize], Some(10_000));
}

/// IEEE 1800 §30.5.1: a delay that becomes negative when it is evaluated
/// again with an annotated specparam is zero too.
#[test]
fn a_negative_reevaluated_delay_is_zero() {
    use Transition::*;
    let design = design("`timescale 1ps/1ps\nmodule gate (output wire y, input wire a);\n    specparam D = 20;\n    buf (y, a); specify (a => y) = (D - 10, 5); endspecify\nendmodule\nmodule top; wire y, a; gate u (.y(y), .a(a)); endmodule\n");
    let top = instance(&design, "top");
    let id = path(&design, instance(&design, "top.u"), "(a => y)");

    let found = delays(&design, top, "(LABEL (ABSOLUTE (D (3))))", Corner::Typ);
    assert_eq!(found.warnings, []);
    let delay = found.path(id).delay;
    assert_eq!(delay[ZeroToOne as usize], Some(0));
    assert_eq!(delay[ZeroToX as usize], Some(0));
    assert_eq!(delay[OneToZero as usize], Some(5_000));
}

/// One path `(a => y)` of a module at the given timescale, annotated with
/// `labels` in picoseconds: its rise delay.
fn labelled_delay(timescale: &str, declared: &str, delay: &str, labels: &str) -> Option<i64> {
    let input = design(&format!(
        "`timescale {timescale}\nmodule gate (output wire y, input wire a);\n\
         {declared}\nbuf (y, a); specify (a => y) = {delay}; endspecify\nendmodule\n\
         module top; wire y, a; gate u (.y(y), .a(a)); endmodule\n"
    ));
    let top = instance(&input, "top");
    let id = path(&input, instance(&input, "top.u"), "(a => y)");
    let found = delays(&input, top, labels, Corner::Typ);
    assert_eq!(found.warnings, [], "{declared} {labels}");
    found.path(id).delay[Transition::ZeroToOne as usize]
}

/// A label keeps the width and sign elaboration gave an integral specparam.
#[test]
fn a_label_keeps_the_width_and_sign_of_the_specparam() {
    let declared = "specparam D = 4'b0001;";
    let of = |delay, labels| labelled_delay("1ps/1ps", declared, delay, labels);
    for labels in ["(LABEL (INCREMENT (D (0))))", "(LABEL (ABSOLUTE (D (1))))"] {
        assert_eq!(of("~D", labels), Some(14_000), "{labels}");
        assert_eq!(of("$bits(D)", labels), Some(4_000), "{labels}");
    }
}

/// An `INCREMENT` adds to the value an expression reads, and only the delay
/// is rounded to the precision.
#[test]
fn an_increment_starts_from_the_typed_value_of_the_specparam() {
    let real = |labels| labelled_delay("1ps/1ps", "specparam D = 1, E = D / 4.0;", "E * 4", labels);
    assert_eq!(real("(LABEL (ABSOLUTE (D (3))))"), Some(3_000));
    assert_eq!(
        real("(LABEL (ABSOLUTE (D (3))) (INCREMENT (E (0))))"),
        Some(3_000)
    );
    // 600 ps is 0.6 of the unit, which the range rounds to 1; 1.6 is 2.
    let ranged = |labels| labelled_delay("1ns/1ps", "specparam [3:0] N = 0;", "N", labels);
    assert_eq!(ranged("(LABEL (ABSOLUTE (N (600))))"), Some(1_000_000));
    assert_eq!(
        ranged("(LABEL (ABSOLUTE (N (600))) (INCREMENT (N (600))))"),
        Some(2_000_000)
    );
}

/// A whole number of module units keeps every bit, beyond what `f64` holds.
#[test]
fn a_whole_label_keeps_every_bit() {
    let of = |delay, labels| labelled_delay("1fs/1fs", "specparam [63:0] D = 0;", delay, labels);
    // The SDF timescale is 1 ps.
    let label = "(LABEL (ABSOLUTE (D (9007199254740.993))))";
    assert_eq!(of("D & 1", label), Some(1));
    assert_eq!(of("D", label), Some(9_007_199_254_740_993));
    let added = "(LABEL (ABSOLUTE (D (9007199254740.993))) (INCREMENT (D (0.002))))";
    assert_eq!(of("D", added), Some(9_007_199_254_740_995));
}

/// A value too large for an integral specparam is truncated and reported.
#[test]
fn a_label_that_does_not_fit_its_specparam_warns() {
    let (input, top, u) = gate("specify specparam D = 4'b0001; (a[0] => y[0]) = D; endspecify");
    let found = delays(&input, top, "(LABEL (ABSOLUTE (D (20))))", Corner::Typ);
    assert_eq!(found.path(path(&input, u, "(a[0]")).delay[T], Some(4_000));
    assert_eq!(found.warnings.len(), 1, "{:?}", found.warnings);
}

/// SDF 3.0 §3-27, §3-28, §3-33; IEEE 1364-2001 §16.2.2, Table 63: a timing
/// check entry matches by type, terminals, edges and conditions.
#[test]
fn timing_checks_match_by_type_terminals_edges_and_conditions() {
    let design = design(FLOP);
    let top = instance(&design, "top");
    let u = instance(&design, "top.u");
    let setup = check(&design, u, "$setup");
    let hold = check(&design, u, "$hold");
    let width = check(&design, u, "$width");
    let found = annotate(
        &design,
        &file(
            U,
            "",
            "(SETUP d (posedge clk) (20)) (HOLD d (posedge clk) (30)) (WIDTH clk (40))",
        ),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(found.check(setup).limits, [Some(20_000)]);
    assert_eq!(found.check(hold).limits, [Some(30_000)]);
    // A `WIDTH` entry without an edge matches a `$width` of any edge.
    assert_eq!(found.check(width).limits, [Some(40_000)]);
    assert_eq!(
        (found.counts.setup, found.counts.hold, found.counts.width),
        (1, 1, 1)
    );

    // A wrong edge, a wrong terminal and a wrong condition match nothing,
    // each with a warning at its line (SDF 3.0 §3-27, §3-28).
    let found = annotate(
        &design,
        &file(U,
            "",
            "(SETUP d (negedge clk) (1))\n  (HOLD en (posedge clk) (2))\n  (WIDTH (COND en clk) (3))",
        ),
        top,
        Corner::Typ,
    );
    let found_warnings = warnings(&found);
    assert_eq!(
        found_warnings
            .iter()
            .map(|(line, _)| *line)
            .collect::<Vec<_>>(),
        [4, 5, 6]
    );
    assert!(
        found_warnings[0].1.contains("negedge"),
        "{found_warnings:?}"
    );
    assert!(found_warnings[1].1.contains("en"), "{found_warnings:?}");
    assert!(found_warnings[2].1.contains("en"), "{found_warnings:?}");
    assert_eq!(found.check(setup).limits, [Some(9_000)]);
}

/// A `SETUPHOLD` annotates both limits of a `$setuphold`, and a `SETUP` or a
/// `HOLD` entry one of them (IEEE 1364-2001 §16.2.2, Table 63); `SCOND` and
/// `CCOND` match the timestamp and the timecheck conditions and take
/// precedence over a `COND` (SDF 3.0 §3-27); the two limits sum to more than
/// zero (SDF 3.0 §3-30).
#[test]
fn setuphold_annotates_both_limits_and_its_conditions_match() {
    let input = design("`timescale 1ps/1ps\nmodule dffc (output reg q, input wire d, input wire clk, input wire en);\n    reg notif;\n    always @(posedge clk) q <= d;\n    specify\n        $setuphold(posedge clk &&& en, d &&& en, 1, 2);\n        $setuphold(posedge clk, d, 3, 4, notif, en, en);\n    endspecify\nendmodule\nmodule top; reg d, clk, en; wire q; dffc u (.q(q), .d(d), .clk(clk), .en(en)); endmodule\n");
    let top = instance(&input, "top");
    let checks: Vec<TimingCheckId> = input
        .design
        .timing_checks_of(instance(&input, "top.u"))
        .collect();
    let (first, second) = (checks[0], checks[1]);
    let found = annotate(
        &input,
        &file(U, "", "(SETUPHOLD (COND en d) (COND en (posedge clk)) (10) (20)) (SETUP d (posedge clk) (30))"),
        top,
        Corner::Typ,
    );
    // The `COND` form matches the `&&&` conditions of the first check alone;
    // the `SETUP` entry, which carries no condition, matches both checks
    // and gives its setup limit to each (SDF 3.0 §3-27).
    assert_eq!(found.warnings, []);
    assert_eq!(found.check(first).limits, [Some(30_000), Some(20_000)]);
    assert_eq!(found.check(second).limits, [Some(30_000), Some(4_000)]);

    let found = annotate(
        &input,
        &file(
            U,
            "",
            "(SETUPHOLD d (posedge clk) (11) (21) (SCOND en) (CCOND en))",
        ),
        top,
        Corner::Typ,
    );
    // `SCOND` and `CCOND` match the timestamp and timecheck conditions of
    // the second check alone.
    assert_eq!(found.warnings, []);
    assert_eq!(found.check(first).limits, [Some(1_000), Some(2_000)]);
    assert_eq!(found.check(second).limits, [Some(11_000), Some(21_000)]);

    let found = annotate(
        &input,
        &file(U, "", "\n  (SETUPHOLD d (posedge clk) (-30) (20))"),
        top,
        Corner::Typ,
    );
    // A sum that is not positive is reported and kept.
    let found_warnings = warnings(&found);
    assert_eq!(found_warnings.len(), 1);
    assert_eq!(found_warnings[0].0, 5);
    assert!(found_warnings[0].1.contains("sum"), "{found_warnings:?}");
    assert_eq!(found.check(second).limits, [Some(-30_000), Some(20_000)]);
    // The second `SETUPHOLD`, which carries no condition, matches both checks.
    assert_eq!(found.check(first).limits, [Some(-30_000), Some(20_000)]);
}

/// SDF 3.0 §3-8: where two entries meet, the later one wins; a cell with
/// `INSTANCE *` annotates every instance of its type below the scope, and a
/// cell with a path annotates the instance it names (§3-9, §3-10).
#[test]
fn later_entries_win_and_a_wildcard_cell_annotates_every_instance() {
    let design = design("`timescale 1ps/1ps\nmodule gate (output wire y, input wire a);\n    assign y = a;\n    specify (a => y) = (1); endspecify\nendmodule\nmodule mid; wire y, a; gate c (.y(y), .a(a)); endmodule\nmodule top;\n    wire a;\n    gate u1 (.y(), .a(a));\n    mid m ();\n    mid n ();\nendmodule\n");
    let top = instance(&design, "top");
    let u1 = instance(&design, "top.u1");
    let m_c = instance(&design, "top.m.c");
    let n_c = instance(&design, "top.n.c");
    let found = annotate(
        &design,
        &file(EVERY_GATE, "(IOPATH a y (10)) (IOPATH a y (20))", ""),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    for id in [u1, m_c, n_c] {
        assert_eq!(
            found.path(path(&design, id, "(a => y)")).delay[T],
            Some(20_000)
        );
    }

    let wildcard = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
         (CELL (CELLTYPE \"gate\") (INSTANCE *) (DELAY (ABSOLUTE (IOPATH a y (30))))))\n",
    );
    let found = annotate(&design, &wildcard, top, Corner::Typ);
    assert_eq!(found.warnings, []);
    for id in [u1, m_c, n_c] {
        assert_eq!(
            found.path(path(&design, id, "(a => y)")).delay[T],
            Some(30_000)
        );
    }

    // Applied at `m`, the same file reaches `m.c` and nothing else.
    let found = annotate(&design, &wildcard, instance(&design, "top.m"), Corner::Typ);
    assert_eq!(found.warnings, []);
    assert_eq!(
        found.path(path(&design, m_c, "(a => y)")).delay[T],
        Some(30_000)
    );
    assert_eq!(
        found.path(path(&design, n_c, "(a => y)")).delay[T],
        Some(1_000)
    );
    assert_eq!(
        found.path(path(&design, u1, "(a => y)")).delay[T],
        Some(1_000)
    );

    // A cell of the wrong type is reported (SDF 3.0 §3-9).
    let wrong = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER /) (TIMESCALE 1ps)\n\
         (CELL (CELLTYPE \"other\") (INSTANCE m/c) (DELAY (ABSOLUTE (IOPATH a y (40))))))\n",
    );
    let found = annotate(&design, &wrong, top, Corner::Typ);
    let found_warnings = warnings(&found);
    assert_eq!(found_warnings.len(), 1);
    assert_eq!(found_warnings[0].0, 2);
    assert!(
        found_warnings[0].1.contains("not of other"),
        "{found_warnings:?}"
    );
    assert_eq!(
        found.path(path(&design, m_c, "(a => y)")).delay[T],
        Some(40_000)
    );
}

/// A wrong instance, a wrong port and a wrong condition each give a warning
/// with the line of the entry, and nothing is annotated.
#[test]
fn a_wrong_instance_a_wrong_port_and_a_wrong_condition_warn() {
    let design = design(FLOP);
    let top = instance(&design, "top");
    let u = instance(&design, "top.u");
    let conditional = path(&design, u, "if (en)");
    let simple = path(&design, u, "(d => q)");
    let found = annotate(
        &design,
        &file(
            U,
            "(IOPATH nosuch q (1) (2))\n  (COND !en (IOPATH clk q (3) (4)))",
            "",
        ),
        top,
        Corner::Typ,
    );
    let found_warnings = warnings(&found);
    assert_eq!(
        found_warnings
            .iter()
            .map(|(line, _)| *line)
            .collect::<Vec<_>>(),
        [3, 4]
    );
    assert!(found_warnings[0].1.contains("nosuch"), "{found_warnings:?}");
    assert!(found_warnings[1].1.contains("!en"), "{found_warnings:?}");
    assert_eq!(found.path(simple).delay[T], Some(7_000));
    assert_eq!(found.path(conditional).delay[T], Some(1_000));

    let misplaced = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
         (CELL (CELLTYPE \"dffc\") (INSTANCE nosuch) (DELAY (ABSOLUTE (IOPATH clk q (1) (2))))))\n",
    );
    let found = annotate(&design, &misplaced, top, Corner::Typ);
    let found_warnings = warnings(&found);
    assert_eq!(found_warnings.len(), 1);
    assert_eq!(found_warnings[0].0, 2);
    assert!(found_warnings[0].1.contains("nosuch"), "{found_warnings:?}");
}

/// SDF 3.0 §3-22, §3-23: an `INTERCONNECT` matches its source and its load;
/// a `PORT` is a delay at the load alone.
#[test]
fn interconnect_matches_its_source_and_its_load() {
    let input = design("`timescale 1ps/1ps\nmodule drv (output wire y, input wire a);\n    assign y = a;\n    specify (a => y) = (0); endspecify\nendmodule\nmodule ld (input wire b, input wire clk);\n    specify $setup(b, posedge clk, 0); endspecify\nendmodule\nmodule top;\n    wire y, b, clk, a;\n    drv d (.y(y), .a(a));\n    ld l (.b(y), .clk(clk));\nendmodule\n");
    let top = instance(&input, "top");
    let d = instance(&input, "top.d");
    let l = instance(&input, "top.l");
    let divider = |delays: &str| {
        read_clean(&format!(
            "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER /) (TIMESCALE 1ps)\n\
             (CELL (CELLTYPE \"top\") (INSTANCE)\n\
             (DELAY (ABSOLUTE {delays}))))\n"
        ))
    };
    let found = annotate(
        &input,
        &divider("(INTERCONNECT d/y l/b (10) (15)) (PORT l/clk (5))"),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!((found.counts.interconnect, found.counts.port), (1, 1));
    assert_eq!(found.interconnects.len(), 2);
    let design = &input.design;
    let d_y = iapyx::sdf::PortRef {
        instance: d,
        object: design
            .lookup(design.instance(d).scope.unwrap(), "y")
            .unwrap(),
        select: None,
    };
    let l_b = iapyx::sdf::PortRef {
        instance: l,
        object: design
            .lookup(design.instance(l).scope.unwrap(), "b")
            .unwrap(),
        select: None,
    };
    let between = found
        .interconnects
        .iter()
        .find(|found| found.source == Some(d_y))
        .unwrap();
    assert_eq!(between.load, l_b);
    assert_eq!(
        (between.delay[T], between.delay[F]),
        (Some(10_000), Some(15_000))
    );

    // A source that is not an output port matches nothing (SDF 3.0 §3-22).
    let found = annotate(
        &input,
        &divider("(INTERCONNECT l/b d/y (1))"),
        top,
        Corner::Typ,
    );
    assert_eq!(warnings(&found).len(), 1);
    assert!(
        found.warnings[0].message.contains("not an output port"),
        "{}",
        found.warnings[0]
    );

    // `PORT` with `INTERCONNECT` on one port is reported (SDF 3.0 §3-23).
    let found = annotate(
        &input,
        &divider("(PORT l/b (1)) (INTERCONNECT d/y l/b (2))"),
        top,
        Corner::Typ,
    );
    assert_eq!(warnings(&found).len(), 1);
    assert!(
        found.warnings[0].message.contains("PORT with INTERCONNECT"),
        "{}",
        found.warnings[0]
    );
}

/// SDF 3.0 §3-12, §3-14, §3-18: pulse limits from `PATHPULSE`,
/// `PATHPULSEPERCENT` and a `delval` with limits.
#[test]
fn pulse_limits_come_from_pathpulse_percent_and_delvals() {
    let design = design(FLOP);
    let top = instance(&design, "top");
    let u = instance(&design, "top.u");
    let simple = path(&design, u, "(d => q)");
    let pulse = |delays: &str| {
        read_clean(&format!(
            "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
             (CELL (CELLTYPE \"dffc\") (INSTANCE u)\n\
             (DELAY {delays})))\n"
        ))
    };
    let found = annotate(
        &design,
        &file(U, "(IOPATH d q ((10) (12) (14)) (20))", ""),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(
        (found.path(simple).reject[T], found.path(simple).error[T]),
        (Some(12_000), Some(14_000))
    );
    // Without limits, the second value sets none: the limit is the delay.
    assert_eq!(found.path(simple).reject[F], None);

    let found = annotate(&design, &pulse("(PATHPULSE d q (3) (4))"), top, Corner::Typ);
    assert_eq!(found.warnings, []);
    assert_eq!(found.path(simple).reject, [Some(3_000); 12]);
    assert_eq!(found.path(simple).error, [Some(4_000); 12]);

    let found = annotate(
        &design,
        &pulse("(PATHPULSEPERCENT d q (50) (75))"),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    let percent = |value: i64| [Some(value * 10i64.pow(15)); 12];
    assert_eq!(found.path(simple).reject_percent, percent(50));
    assert_eq!(found.path(simple).error_percent, percent(75));
    assert_eq!(found.path(simple).reject, [None; 12]);
}
/// The design and its instance `top.u`, a `gate` with the body given.
fn gate(body: &str) -> (SdfElaboration, InstanceId, InstanceId) {
    let design = design(&format!(
        "`timescale 1ps/1ps\nmodule gate (output wire [1:0] y, input wire [1:0] a, input wire en);\n\
         {body}\nendmodule\n\
         module top; wire [1:0] y, a; wire en; gate u (.y(y), .a(a), .en(en)); endmodule\n"
    ));
    let top = instance(&design, "top");
    let u = instance(&design, "top.u");
    (design, top, u)
}

fn delays(
    design: &SdfElaboration,
    top: InstanceId,
    sdf: &str,
    corner: Corner,
) -> iapyx::sdf::Annotation {
    let file = read_clean(&format!(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
         (CELL (CELLTYPE \"gate\") (INSTANCE u)\n{sdf}))\n"
    ));
    annotate(design, &file, top, corner)
}

/// The design's delays are the values of the constant evaluator (IEEE
/// 1364-2005 §5): a system function, an unknown bit and a `min:typ:max`
/// specparam.
#[test]
fn design_delays_are_the_constant_evaluators() {
    let (design, top, u) = gate(
        "specify specparam M = 1:2:3; (a[0] => y[0]) = $clog2(16); \
         (a[1] => y[1]) = 4'b1x01; (en => y[0]) = M + 1; endspecify",
    );
    for (corner, expected) in [(Corner::Min, 2_000), (Corner::Max, 4_000)] {
        let found = delays(&design, top, "", corner);
        assert_eq!(found.path(path(&design, u, "(a[0]")).delay[T], Some(4_000));
        assert_eq!(found.path(path(&design, u, "(a[1]")).delay[T], None);
        assert_eq!(found.path(path(&design, u, "(en")).delay[T], Some(expected));
    }
}

/// IEEE 1364-2001 §16.2.3: an expression that reads an annotated specparam,
/// directly or through other specparams, is evaluated with the new value.
#[test]
fn a_label_reaches_the_delays_that_read_the_specparam() {
    let (input, top, u) = gate(
        "specify specparam D = 1; specparam E = D; specparam G = E + 1; \
         (a[0] => y[0]) = D; (a[1] => y[1]) = D * 2; (en => y[0]) = E; \
         (en => y[1]) = G; endspecify",
    );
    let delay = |found: &iapyx::sdf::Annotation, text| found.path(path(&input, u, text)).delay[T];
    let all = |found: &iapyx::sdf::Annotation| {
        ["(a[0]", "(a[1]", "(en => y[0]", "(en => y[1]"].map(|text| delay(found, text))
    };
    let before = input.design.paths().to_vec();
    let found = delays(&input, top, "(LABEL (ABSOLUTE (D (5))))", Corner::Typ);
    assert_eq!(found.warnings, []);
    assert_eq!(all(&found), [5_000, 10_000, 5_000, 6_000].map(Some));

    let found = delays(&input, top, "(LABEL (INCREMENT (D (4))))", Corner::Typ);
    assert_eq!(all(&found), [5_000, 10_000, 5_000, 6_000].map(Some));

    // An increment of a dependent specparam adds to what it evaluates to
    // with the labels before it.
    let found = delays(
        &input,
        top,
        "(LABEL (ABSOLUTE (D (5))) (INCREMENT (E (2))))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(all(&found), [5_000, 10_000, 7_000, 8_000].map(Some));

    // An explicit delay wins over the label.
    let found = delays(
        &input,
        top,
        "(DELAY (ABSOLUTE (IOPATH a[1] y[1] (9)))) (LABEL (ABSOLUTE (D (5))))",
        Corner::Typ,
    );
    assert_eq!(delay(&found, "(a[1]"), Some(9_000));
    assert_eq!(delay(&found, "(en => y[0]"), Some(5_000));

    // The design is not changed.
    assert_eq!(input.design.paths(), before);
    assert_eq!(
        all(&delays(&input, top, "", Corner::Typ)),
        [1, 2, 1, 2].map(|d| Some(d * 1_000))
    );
}

/// A failed increment overrides the declaration until another label replaces
/// it, including when an expression reads a second label with a known value.
#[test]
fn an_unknown_label_stays_unknown_when_its_initializer_becomes_known_again() {
    let (design, top, u) = gate(
        "specify specparam D = 1, M = 8 / D; specparam N = M + 1; \
         (a[0] => y[0]) = M + D; (a[1] => y[1]) = D + M; \
         (en => y[0]) = N; (en => y[1]) = D; endspecify",
    );
    let labels = "(ABSOLUTE (D (0))) (INCREMENT (M (1))) (ABSOLUTE (D (4)))";
    let found = delays(&design, top, &format!("(LABEL {labels})"), Corner::Typ);
    for text in ["(a[0]", "(a[1]", "(en => y[0]"] {
        assert_eq!(found.path(path(&design, u, text)).delay[T], None, "{text}");
    }
    assert_eq!(
        found.path(path(&design, u, "(en => y[1]")).delay[T],
        Some(4_000)
    );
    assert!(found
        .warnings
        .iter()
        .any(|warning| warning.message.contains("increment of M")));

    // Incrementing a reader of M also leaves it unknown, even if M is
    // subsequently replaced with a known value.
    let found = delays(
        &design,
        top,
        &format!("(LABEL {labels} (INCREMENT (N (1))) (ABSOLUTE (M (7))))"),
        Corner::Typ,
    );
    assert_eq!(found.path(path(&design, u, "(en => y[0]")).delay[T], None);

    let found = delays(
        &design,
        top,
        &format!("(LABEL {labels} (ABSOLUTE (M (7))))"),
        Corner::Typ,
    );
    assert_eq!(found.path(path(&design, u, "(a[0]")).delay[T], Some(11_000));
    assert_eq!(
        found.path(path(&design, u, "(en => y[0]")).delay[T],
        Some(8_000)
    );
}

/// A function body that reads a specparam's value already has an elaboration
/// diagnostic, before an SDF file can change the delay.
#[test]
fn a_constant_function_body_cannot_hide_a_specparam_value_read() {
    for (module, specify) in [("specparam D = 1;", ""), ("", "specparam D = 1;")] {
        let text = format!(
            "module m(input a, output y); {module}
                   function integer f(); f = D; endfunction
                   specify {specify} (a => y) = f(); endspecify endmodule"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&text);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let input = elaborate_for_sdf(vec![SourceFile::new("m.sv", parse)], None);
        assert!(input.has_errors());
        let diagnostics = input.render();
        assert!(
            diagnostics.contains(
                "`D` is a specparam: its value is unavailable in this constant expression"
            ),
            "{diagnostics}"
        );
    }
}

/// The annotated values are read with the semantics of elaboration: several
/// in one expression, `min:typ:max` at the corner, parameters, the range of a
/// specparam, a constant function, integer and real arithmetic.
#[test]
fn a_reevaluated_expression_has_the_semantics_of_elaboration() {
    let (design, top, u) = gate(
        "parameter P = 3; \
         function integer twice(input integer v); twice = v * 2; endfunction \
         specify specparam D = 1, F = 2; specparam [3:0] N = 1; specparam R = 1.0; \
         specparam M = D + 1 : D + 2 : D + 3; \
         (a[0] => y[0]) = D * P + F; (a[1] => y[1]) = M; \
         (en => y[0]) = N + 0; (en => y[1]) = twice(D) + D / 2; \
         (a[0] => y[1]) = R / 2; (a[1] => y[0]) = N; endspecify",
    );
    let sdf = "(LABEL (ABSOLUTE (D (5)) (F (7)) (N (18)) (R (5))))";
    for (corner, mintypmax) in [(Corner::Min, 6), (Corner::Typ, 7), (Corner::Max, 8)] {
        let found = delays(&design, top, sdf, corner);
        assert_eq!(found.warnings, []);
        for (text, expected) in [
            ("(a[0] => y[0]", 22_000),
            ("(a[1] => y[1]", mintypmax * 1_000),
            ("(en => y[0]", 2_000),
            ("(en => y[1]", 12_000),
            ("(a[0] => y[1]", 3_000),
            ("(a[1] => y[0]", 2_000),
        ] {
            let delay = found.path(path(&design, u, text)).delay[T];
            assert_eq!(delay, Some(expected), "{text} {corner:?}");
        }
    }
}

/// Timing check limits, the `$width` threshold and the `PATHPULSE$` limits
/// that depend on an annotated specparam are evaluated again, and an explicit
/// entry still wins.
#[test]
fn a_label_reaches_checks_thresholds_and_pulse_limits() {
    let (design, top, u) = gate(
        "specify specparam D = 1; specparam E = D + 1; \
         specparam PATHPULSE$ = (D * 2, E * 3); (en => y[0]) = 20; \
         $setup(a[0], posedge en, D * 3); $hold(posedge en, a[0], E); \
         $width(posedge en, D * 4, E - 1); endspecify",
    );
    let label = "(LABEL (ABSOLUTE (D (5))))";
    let found = delays(&design, top, label, Corner::Typ);
    assert_eq!(found.warnings, []);
    let pulse = found.path(path(&design, u, "(en"));
    assert_eq!(
        (pulse.reject[T], pulse.error[T]),
        (Some(10_000), Some(18_000))
    );
    let limits =
        |found: &iapyx::sdf::Annotation, text| found.check(check(&design, u, text)).clone();
    assert_eq!(limits(&found, "$setup").limits, [Some(15_000)]);
    assert_eq!(limits(&found, "$hold").limits, [Some(6_000)]);
    assert_eq!(limits(&found, "$width").limits, [Some(20_000)]);
    assert_eq!(limits(&found, "$width").threshold, Some(5_000));

    let found = delays(
        &design,
        top,
        &format!("(TIMINGCHECK (SETUP a[0] (posedge en) (9))) (DELAY (PATHPULSE (3) (4))) {label}"),
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(limits(&found, "$setup").limits, [Some(9_000)]);
    let pulse = found.path(path(&design, u, "(en"));
    assert_eq!(
        (pulse.reject[T], pulse.error[T]),
        (Some(3_000), Some(4_000))
    );
}

/// Each instance is read with its own parameters and labels, a label value
/// with a fraction of the unit is a real, and an expression with no value
/// under the labels is unknown with a warning.
#[test]
fn a_label_is_read_in_its_own_instance_and_unit() {
    let design = design(
        "`timescale 1ns/1ps
module gate #(parameter P = 1) (output wire y, z, input wire a);
    specparam D = 1;
    specify (a => y) = D * P; (a => z) = 8 / D; endspecify
endmodule
module top;
    wire a, y, z, v, w;
    gate u (.y(y), .z(z), .a(a));
    gate #(.P(4)) s (.y(v), .z(w), .a(a));
endmodule
",
    );
    let top = instance(&design, "top");
    let annotated = |sdf: &str| {
        let file = read_clean(&format!(
            "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n{sdf})\n"
        ));
        annotate(&design, &file, top, Corner::Typ)
    };
    let delays = |found: &iapyx::sdf::Annotation, name: &str| {
        let gate = instance(&design, name);
        ["(a => y)", "(a => z)"].map(|text| found.path(path(&design, gate, text)).delay[T])
    };
    let found = annotated(
        "(CELL (CELLTYPE \"gate\") (INSTANCE u) (LABEL (ABSOLUTE (D (2500)))))
         (CELL (CELLTYPE \"gate\") (INSTANCE s) (LABEL (ABSOLUTE (D (2000)))))",
    );
    assert_eq!(found.warnings, []);
    assert_eq!(delays(&found, "top.u"), [Some(2_500_000), Some(3_200_000)]);
    assert_eq!(delays(&found, "top.s"), [Some(8_000_000), Some(4_000_000)]);

    // An integer divided by zero is unknown.
    let found = annotated("(CELL (CELLTYPE \"gate\") (INSTANCE u) (LABEL (ABSOLUTE (D (0)))))");
    assert_eq!(delays(&found, "top.u"), [Some(0), None]);
    assert_eq!(delays(&found, "top.s"), [Some(4_000_000), Some(8_000_000)]);
    assert_eq!(found.warnings.len(), 1, "{:?}", warnings(&found));
    assert!(found.warnings[0].message.contains("has no value"));
}

/// A selected terminal matches the paths that share a bit with it, and a
/// `COND` the condition as the source spells it (SDF 3.0 §3-20).
#[test]
fn selects_and_conditions_match_as_written() {
    let (design, top, u) = gate(
        "specify (a[0] => y[0]) = 1; (a[1] => y[1]) = 2; \
         if (en == 1'b1) (en => y[1]) = 3; endspecify",
    );
    let found = delays(
        &design,
        top,
        "(DELAY (ABSOLUTE (IOPATH a[0] y[0] (10)) (COND en == 1'b1 (IOPATH en y[1] (30)))))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(found.path(path(&design, u, "(a[0]")).delay[T], Some(10_000));
    assert_eq!(found.path(path(&design, u, "(a[1]")).delay[T], Some(2_000));
    assert_eq!(found.path(path(&design, u, "if")).delay[T], Some(30_000));

    let found = delays(
        &design,
        top,
        "(DELAY (ABSOLUTE (IOPATH a[2] y[0] (10))))",
        Corner::Typ,
    );
    assert_eq!(found.warnings.len(), 1);
    assert!(found.warnings[0].message.contains("a[2]"));
}

/// IEEE 1364-2001 Table 63: the first port of `RECOVERY`, `REMOVAL` and
/// `RECREM` is the control signal, the reference event of the check.
#[test]
fn recovery_removal_and_recrem_match_the_control_first() {
    let design = design(
        "`timescale 1ps/1ps\nmodule gate (input wire rst, input wire clk);\n\
         specify $recovery(posedge rst, posedge clk, 1); $removal(posedge rst, posedge clk, 2); \
         $recrem(posedge rst, posedge clk, 3, 4); endspecify\nendmodule\n\
         module top; wire rst, clk; gate u (.rst(rst), .clk(clk)); endmodule\n",
    );
    let top = instance(&design, "top");
    let u = instance(&design, "top.u");
    let found = delays(
        &design,
        top,
        "(TIMINGCHECK (RECOVERY (posedge rst) (posedge clk) (10)) \
         (REMOVAL (posedge rst) (posedge clk) (20)))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    let limits =
        |found: &iapyx::sdf::Annotation, text| found.check(check(&design, u, text)).limits.clone();
    assert_eq!(limits(&found, "$recovery"), [Some(10_000)]);
    assert_eq!(limits(&found, "$removal"), [Some(20_000)]);
    assert_eq!(limits(&found, "$recrem"), [Some(10_000), Some(20_000)]);

    let found = delays(
        &design,
        top,
        "(TIMINGCHECK (RECREM (posedge rst) (posedge clk) (30) (40)))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(limits(&found, "$recrem"), [Some(30_000), Some(40_000)]);
    // The same entry gives its first value to `$recovery` and its second to
    // `$removal` (Table 63).
    assert_eq!(limits(&found, "$recovery"), [Some(30_000)]);
    assert_eq!(limits(&found, "$removal"), [Some(40_000)]);
    assert_eq!(found.counts.recrem, 1);

    // A cell of the separate checks alone takes the same entry.
    let (split, found) = annotated(
        "$recovery(posedge rst, posedge clk, 1); $removal(posedge rst, posedge clk, 2);",
        "(TIMINGCHECK (RECREM (posedge rst) (posedge clk) (30) (40)))",
    );
    assert_eq!(found.warnings, []);
    assert_eq!(limits_of(&split, &found, "$recovery"), [Some(30_000)]);
    assert_eq!(limits_of(&split, &found, "$removal"), [Some(40_000)]);
    assert_eq!(found.counts.recrem, 1);
    // A null value leaves the separate check's limit.
    let (split, found) = annotated(
        "$recovery(posedge rst, posedge clk, 1); $removal(posedge rst, posedge clk, 2);",
        "(TIMINGCHECK (RECREM (posedge rst) (posedge clk) () (40)))",
    );
    assert_eq!(found.warnings, []);
    assert_eq!(limits_of(&split, &found, "$recovery"), [Some(1_000)]);
    assert_eq!(limits_of(&split, &found, "$removal"), [Some(40_000)]);
}

/// The limits of the check of `top.u` whose text starts with `prefix`.
fn limits_of(
    design: &SdfElaboration,
    found: &iapyx::sdf::Annotation,
    prefix: &str,
) -> Vec<Option<i64>> {
    found
        .check(check(design, instance(design, "top.u"), prefix))
        .limits
        .clone()
}

/// A `gate` cell of `top.u` with the timing checks given, annotated with the
/// `TIMINGCHECK` section given.
fn annotated(body: &str, sdf: &str) -> (SdfElaboration, iapyx::sdf::Annotation) {
    let design = design(&format!(
        "`timescale 1ps/1ps\nmodule gate (input wire d, input wire clk, input wire rst, input wire en);\n\
         reg notif;\n    specify {body} endspecify\nendmodule\n\
         module top; wire d, clk, rst, en; gate u (.d(d), .clk(clk), .rst(rst), .en(en)); endmodule\n"
    ));
    let found = delays(&design, instance(&design, "top"), sdf, Corner::Typ);
    (design, found)
}

/// IEEE 1364-2001 §16.2.2, Table 63: a `SETUPHOLD` gives its first value to
/// `$setup` and its second to `$hold`, the data port first; one entry
/// annotates the separate checks and the combined one; a null value leaves
/// the separate check's limit, and an edge or a condition the entry carries
/// must be the check's own.
#[test]
fn setuphold_reaches_the_separate_setup_and_hold() {
    let split = "$setup(d, posedge clk, 9); $hold(posedge clk, d, 10);";
    let (design, found) = annotated(split, "(TIMINGCHECK (SETUPHOLD d (posedge clk) (3) (4)))");
    assert_eq!(found.warnings, []);
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(3_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(4_000)]);
    assert_eq!(found.counts.setup_hold, 1);

    // With the clock first the entry names other terminals and matches nothing.
    let (design, found) = annotated(split, "(TIMINGCHECK (SETUPHOLD (posedge clk) d (3) (4)))");
    let found_warnings = warnings(&found);
    assert_eq!(found_warnings.len(), 1);
    assert!(
        found_warnings[0].1.contains("is not the check's"),
        "{found_warnings:?}"
    );
    assert_eq!(found.counts.setup_hold, 0);
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(9_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(10_000)]);

    // A null value leaves the separate check's limit.
    let (design, found) = annotated(split, "(TIMINGCHECK (SETUPHOLD d (posedge clk) () (4)))");
    assert_eq!(found.warnings, []);
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(9_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(4_000)]);

    // One entry annotates the separate checks and the combined one.
    let (design, found) = annotated(
        "$setup(d, posedge clk, 9); $hold(posedge clk, d, 10); $setuphold(posedge clk, d, 1, 2);",
        "(TIMINGCHECK (SETUPHOLD d (posedge clk) (3) (4)))",
    );
    assert_eq!(found.warnings, []);
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(3_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(4_000)]);
    assert_eq!(
        limits_of(&design, &found, "$setuphold("),
        [Some(3_000), Some(4_000)]
    );
    assert_eq!(found.counts.setup_hold, 1);

    // An edge or a condition the entry carries must be the check's own:
    // `$setup` has the condition, `$hold` another edge and `$setuphold` no
    // condition; the two keep their limits.
    let (design, found) = annotated(
        "$setup(d &&& en, posedge clk, 9); $hold(negedge clk, d, 10); $setuphold(posedge clk, d, 1, 2);",
        "(TIMINGCHECK (SETUPHOLD (COND en d) (posedge clk) (3) (4)))",
    );
    assert_eq!(found.warnings, []);
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(3_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(10_000)]);
    assert_eq!(
        limits_of(&design, &found, "$setuphold("),
        [Some(1_000), Some(2_000)]
    );
    assert_eq!(found.counts.setup_hold, 1);
}

/// A `SCOND` or `CCOND` of a `SETUPHOLD` or a `RECREM` reaches a check that
/// has a timestamp or a timecheck condition, `$setuphold` and `$recrem`
/// alone (IEEE 1364-2001 §16.2.2, Table 63; SDF 3.0 §3-27); a negative value
/// reaches a check that takes one, and the others keep their limit, which is
/// reported.
#[test]
fn a_condition_or_a_negative_value_reaches_the_check_that_takes_it() {
    let split = "$setup(d, posedge clk, 9); $hold(posedge clk, d, 10); \
                 $recovery(posedge rst, posedge clk, 5); $removal(posedge rst, posedge clk, 6);";
    let combined = "$setuphold(posedge clk, d, 1, 2, notif, en, en); \
                    $recrem(posedge rst, posedge clk, 7, 8, notif, en, en);";
    let conditioned = "(TIMINGCHECK (SETUPHOLD d (posedge clk) (3) (4) (SCOND en) (CCOND en)) \
                       (RECREM (posedge rst) (posedge clk) (3) (4) (SCOND en) (CCOND en)))";

    // The combined checks have the conditions and take the values; the
    // separate checks have none and keep their limits.
    let (design, found) = annotated(&format!("{split} {combined}"), conditioned);
    assert_eq!(found.warnings, []);
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(9_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(10_000)]);
    assert_eq!(
        limits_of(&design, &found, "$setuphold("),
        [Some(3_000), Some(4_000)]
    );
    assert_eq!(limits_of(&design, &found, "$recovery("), [Some(5_000)]);
    assert_eq!(limits_of(&design, &found, "$removal("), [Some(6_000)]);
    assert_eq!(
        limits_of(&design, &found, "$recrem("),
        [Some(3_000), Some(4_000)]
    );
    assert_eq!((found.counts.setup_hold, found.counts.recrem), (1, 1));

    // On a cell of separate checks alone the entries match nothing and say why.
    let (design, found) = annotated(
        split,
        "(TIMINGCHECK (SETUPHOLD d (posedge clk) (3) (4) (SCOND en))\n  \
         (RECREM (posedge rst) (posedge clk) (3) (4) (CCOND en)))",
    );
    let found_warnings = warnings(&found);
    assert_eq!(
        found_warnings
            .iter()
            .map(|(line, _)| *line)
            .collect::<Vec<_>>(),
        [3, 4]
    );
    assert!(
        found_warnings[0]
            .1
            .contains("timestamp has condition `en` and the check none"),
        "{found_warnings:?}"
    );
    assert!(
        found_warnings[1]
            .1
            .contains("timecheck has condition `en` and the check none"),
        "{found_warnings:?}"
    );
    assert_eq!((found.counts.setup_hold, found.counts.recrem), (0, 0));
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(9_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(10_000)]);
    assert_eq!(limits_of(&design, &found, "$recovery("), [Some(5_000)]);
    assert_eq!(limits_of(&design, &found, "$removal("), [Some(6_000)]);

    // A negative value is not given to a check that takes none: it keeps its
    // limit, which is reported; the combined check takes it, and the other
    // value still reaches its separate check.
    let (design, found) = annotated(
        &format!("{split} {combined}"),
        "(TIMINGCHECK (SETUPHOLD d (posedge clk) (-3) (4)) \
         (RECREM (posedge rst) (posedge clk) (5) (-4)))",
    );
    let found_warnings = warnings(&found);
    assert_eq!(
        found_warnings
            .iter()
            .map(|(line, _)| *line)
            .collect::<Vec<_>>(),
        [3, 3]
    );
    assert!(
        found_warnings[0]
            .1
            .contains("$setup takes no negative limit; its limit is left unchanged"),
        "{found_warnings:?}"
    );
    assert!(
        found_warnings[1]
            .1
            .contains("$removal takes no negative limit; its limit is left unchanged"),
        "{found_warnings:?}"
    );
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(9_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(4_000)]);
    assert_eq!(
        limits_of(&design, &found, "$setuphold("),
        [Some(-3_000), Some(4_000)]
    );
    assert_eq!(limits_of(&design, &found, "$recovery("), [Some(5_000)]);
    assert_eq!(limits_of(&design, &found, "$removal("), [Some(6_000)]);
    assert_eq!(
        limits_of(&design, &found, "$recrem("),
        [Some(5_000), Some(-4_000)]
    );
    assert_eq!((found.counts.setup_hold, found.counts.recrem), (1, 1));

    // Two negative values leave both separate checks alone, in one report
    // beside the one for their sum.
    let (design, found) = annotated(split, "(TIMINGCHECK (SETUPHOLD d (posedge clk) (-3) (-4)))");
    let found_warnings = warnings(&found);
    assert_eq!(found_warnings.len(), 2);
    assert!(found_warnings[0].1.contains("sum"), "{found_warnings:?}");
    assert!(
        found_warnings[1]
            .1
            .contains("$setup and $hold take no negative limit; their limits are left unchanged"),
        "{found_warnings:?}"
    );
    assert_eq!(limits_of(&design, &found, "$setup("), [Some(9_000)]);
    assert_eq!(limits_of(&design, &found, "$hold("), [Some(10_000)]);
    assert_eq!(found.counts.setup_hold, 1);
}

/// SDF 3.0 §3-35; IEEE 1364-2001 §16.2.2, Table 63: a `NOCHANGE` gives its
/// first value to the start edge offset of `$nochange` and its second to the
/// end edge offset, a null value leaves the offset, and an offset may be
/// negative.
#[test]
fn nochange_annotates_each_offset_with_its_own_value() {
    for (values, offsets) in [
        ("(3) (7)", [3_000, 7_000]),
        ("() (7)", [9_000, 7_000]),
        ("(3) ()", [3_000, 10_000]),
        ("(-3) ()", [-3_000, 10_000]),
        ("() (-7)", [9_000, -7_000]),
    ] {
        let (design, found) = annotated(
            "$nochange(posedge clk, d, 9, 10);",
            &format!("(TIMINGCHECK (NOCHANGE (posedge clk) d {values}))"),
        );
        assert_eq!(found.warnings, [], "{values}");
        assert_eq!(
            limits_of(&design, &found, "$nochange("),
            offsets.map(Some),
            "{values}"
        );
        assert_eq!(found.counts.no_change, 1, "{values}");
    }
}

fn sv_design(text: &str) -> SdfElaboration {
    let parse = iapyx_syntax::Language::SystemVerilog.parse(text);
    assert!(parse.is_ok(), "{}", parse.render("t.sv"));
    let input = elaborate_for_sdf(vec![SourceFile::new("t.sv", parse)], None);
    assert!(!input.has_errors(), "{}", input.render());
    input
}

fn explicit_ports() -> SdfElaboration {
    sv_design(concat!(
        "`timescale 1ps/1ps\n",
        "module gate(input .A(x[0]), input .B(x[1]), input .C({p,q}), output y);\n",
        "  wire [1:0] x; wire p, q;\n",
        "  specify (x[0] => y) = 1; (x[1] => y) = 2; endspecify endmodule\n",
        "module top; wire a, b, y; gate u(a, b, {a,b}, y); endmodule\n",
    ))
}

#[test]
fn explicit_ansi_port_delays_keep_the_bits_of_each_alias() {
    let input = explicit_ports();
    let top = instance(&input, "top");
    let delays = file(
        r#"(CELLTYPE "top") (INSTANCE)"#,
        "(PORT u.A (5)) (PORT u.B (8))",
        "",
    );
    let found = annotate(&input, &delays, top, Corner::Typ);
    assert_eq!(found.warnings, []);
    assert_eq!(found.interconnects.len(), 2);
    for (delay, bit) in [(5_000, 0), (8_000, 1)] {
        let entry = found
            .interconnects
            .iter()
            .find(|entry| entry.delay[T] == Some(delay))
            .unwrap();
        assert_eq!(input.design.object(entry.load.object).name, "x");
        assert_eq!(entry.load.select, Some((bit, bit)));
    }
}

#[test]
fn explicit_ansi_port_iopath_only_updates_the_aliased_bit() {
    let input = explicit_ports();
    let top = instance(&input, "top");
    let u = instance(&input, "top.u");
    let found = annotate(
        &input,
        &file(GATE_U, "(IOPATH A y (9))", ""),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    assert_eq!(found.path(path(&input, u, "(x[0]")).delay[T], Some(9_000));
    assert_eq!(found.path(path(&input, u, "(x[1]")).delay[T], Some(2_000));
}

#[test]
fn explicit_ansi_port_path_entries_require_the_named_direction() {
    let input = sv_design(concat!(
        "`timescale 1ps/1ps\n",
        "module gate(input .A(x), output .B(x), input .C(y), output .Y(y));\n",
        "  wire x,y; specify (x => y) = 1; endspecify endmodule\n",
        "module top; wire a,b,c,d; gate u(a,b,c,d); endmodule",
    ));
    let top = instance(&input, "top");
    let id = path(&input, instance(&input, "top.u"), "(x => y)");
    for entry in ["(IOPATH B Y (8))", "(IOPATH A C (8))", "(DEVICE C (4))"] {
        let found = annotate(&input, &file(GATE_U, entry, ""), top, Corner::Typ);
        assert_eq!(found.path(id).delay[T], Some(1_000), "{entry}");
        assert_eq!(found.warnings.len(), 1, "{entry}");
        assert_eq!(found.counts.iopath + found.counts.device, 0);
    }
    for entry in ["(IOPATH A Y (5))", "(DEVICE Y (5))", "(IOPATH x y (5))"] {
        let found = annotate(&input, &file(GATE_U, entry, ""), top, Corner::Typ);
        assert_eq!(found.warnings, [], "{entry}");
        assert_eq!(found.path(id).delay[T], Some(5_000), "{entry}");
    }
    let pulses = read_clean(&format!(
        "(DELAYFILE (SDFVERSION \"3.0\") (TIMESCALE 1ps) (CELL {GATE_U}\n\
         (DELAY (PATHPULSE A Y (2)) (PATHPULSE B Y (3)) (PATHPULSEPERCENT A C (40)))))"
    ));
    let found = annotate(&input, &pulses, top, Corner::Typ);
    assert_eq!(found.warnings.len(), 2, "{:?}", warnings(&found));
    assert_eq!(found.path(id).reject[T], Some(2_000));
    assert_eq!(found.path(id).reject_percent[T], None);
}

#[test]
fn explicit_ansi_port_timing_checks_exclude_ref_aliases() {
    let input = sv_design(concat!(
        "`timescale 1ps/1ps\n",
        "module gate(input a, output logic y, ref .R(y));\n",
        "  specify $setup(y, posedge a, 2); endspecify endmodule\n",
        "module top; logic b; wire a,c; gate u(a,c,b); endmodule",
    ));
    let id = check(&input, instance(&input, "top.u"), "$setup");
    let found = annotate(
        &input,
        &file(
            GATE_U,
            "",
            "(SETUP y (posedge a) (3)) (SETUP R (posedge a) (4))",
        ),
        instance(&input, "top"),
        Corner::Typ,
    );
    assert_eq!(found.warnings.len(), 1, "{:?}", warnings(&found));
    assert_eq!(found.check(id).limits, [Some(3_000)]);
}

#[test]
fn explicit_ansi_port_subscripts_distinguish_a_slice_from_a_row() {
    let input = sv_design(concat!(
        "module gate(input .A(x[3:3]), input .B(x[2])); wire [3:0][1:0] x; endmodule\n",
        "module top; wire [1:0] w; gate u(w,w); endmodule",
    ));
    let found = annotate(
        &input,
        &file(
            GATE_U,
            "(PORT A[0] (5)) (PORT A[1] (6)) (PORT B[0] (7))",
            "",
        ),
        instance(&input, "top"),
        Corner::Typ,
    );
    assert_eq!(found.warnings.len(), 2, "{:?}", warnings(&found));
    assert_eq!(found.counts.port, 1);
    assert_eq!(found.interconnects[0].load.select, Some((3, 3)));
    assert_eq!(found.interconnects[0].delay[T], Some(5_000));
}

#[test]
fn explicit_ansi_port_subscripts_are_relative_to_the_selected_part() {
    let input = sv_design(concat!(
        "module gate(input .A(x[6:4]), output .Y(x[2:0]), input .p(p[2:4]));\n",
        "  wire [6:0] x; wire [0:7] p; endmodule\n",
        "module top; wire [2:0] a, b, c; gate u(a, b, c); endmodule\n",
    ));
    let top = instance(&input, "top");
    let found = annotate(
        &input,
        &file(
            GATE_U,
            "(PORT A[1] (1)) (PORT p[1] (2)) (PORT Y (3)) (PORT x[2] (4)) (PORT A[3] (5))",
            "",
        ),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings.len(), 3, "{:?}", warnings(&found));
    assert_eq!(found.counts.port, 2);
    assert_eq!(found.interconnects[0].load.select, Some((5, 5)));
    assert_eq!(found.interconnects[1].load.select, Some((3, 3)));
}

#[test]
fn explicit_ansi_port_delays_skip_unrepresentable_bindings() {
    let input = explicit_ports();
    let top = instance(&input, "top");
    let found = annotate(
        &input,
        &file(GATE_U, "(PORT C (5)) (PORT A[1] (8))", ""),
        top,
        Corner::Typ,
    );
    assert_eq!(found.warnings.len(), 2);
    assert_eq!(found.counts.port, 0);
    assert!(found.interconnects.is_empty());
}

/// SDF 3.0 §3-22: an `INTERCONNECT` joins two ports of one net, a wire
/// starts with no delay, and a `NETDELAY` names a net.
#[test]
fn an_interconnect_follows_the_connections_of_the_design() {
    let design = design(
        "`timescale 1ps/1ps\nmodule gate (output wire y, input wire a);\n\
         parameter P = 1; assign y = a;\nendmodule\n\
         module mid (input wire [1:0] in); gate g (.y(), .a(in[1])); endmodule\n\
         module top; wire [1:0] w; wire other;\n\
         gate d (.y(w[1]), .a(other)); gate e (.y(w[0]), .a(other));\n\
         mid m (.in(w)); endmodule\n",
    );
    let top = instance(&design, "top");
    let run = |delays: &str| {
        let file = read_clean(&format!(
            "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
             (CELL (CELLTYPE \"top\") (INSTANCE)\n(DELAY {delays})))\n"
        ));
        annotate(&design, &file, top, Corner::Typ)
    };
    let found = run("(INCREMENT (INTERCONNECT d.y m.g.a (5)))");
    assert_eq!(found.warnings, []);
    assert_eq!(found.interconnects[0].delay[T], Some(5_000));

    for wrong in [
        "(ABSOLUTE (INTERCONNECT e.y m.g.a (5)))",
        "(ABSOLUTE (INTERCONNECT d.y e.a (5)))",
        "(ABSOLUTE (NETDELAY d.P (5)))",
    ] {
        let found = run(wrong);
        assert_eq!(found.warnings.len(), 1, "{wrong}");
        assert_eq!(found.counts.interconnect + found.counts.net_delay, 0);
    }
}

/// SDF 3.0 §3-17: an empty slot keeps its limit, and a limit given to one
/// transition leaves the percentages of the others; an empty value is
/// neither a single number nor a triple (§3-18).
#[test]
fn pulse_limits_are_independent() {
    let (design, top, u) = gate("specify (en => y[0]) = 1; endspecify");
    let found = delays(
        &design,
        top,
        "(DELAY (ABSOLUTE (IOPATH en y[0] ((10) (2) (3))) (IOPATH en y[0] ((10) () (4)))))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    let timing = found.path(path(&design, u, "(en"));
    assert_eq!(
        (timing.reject[T], timing.error[T]),
        (Some(2_000), Some(4_000))
    );

    let found = delays(
        &design,
        top,
        "(DELAY (PATHPULSEPERCENT en y[0] (50) (75)) (ABSOLUTE (IOPATH en y[0] ((10) (2) ()) ())))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    let timing = found.path(path(&design, u, "(en"));
    assert_eq!(
        (timing.reject_percent[T], timing.reject[T]),
        (None, Some(2_000))
    );
    assert!(timing.error_percent[T].is_some());
    assert!(timing.reject_percent[F].is_some());

    let found = delays(
        &design,
        top,
        "(DELAY (ABSOLUTE (IOPATH en y[0] (1:2:3) ())))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
}

/// SDF 3.0 §3-19; IEEE 1364-2001 §14.2.5: both ends of an entry belong to
/// one arc, and an entry for one bit keeps what another gave the next.
#[test]
fn an_iopath_selects_arcs_of_a_path() {
    let (input, top, u) = gate("specify (a => y) = 1; endspecify");
    let id = path(&input, u, "(a => y)");
    let design = &input.design;
    let object = |name| {
        design
            .lookup(design.instance(u).scope.unwrap(), name)
            .unwrap()
    };
    let (a, y) = (object("a"), object("y"));
    let found = delays(
        &input,
        top,
        "(DELAY (ABSOLUTE (IOPATH a[0] y[1] (9))))",
        Corner::Typ,
    );
    assert_eq!((found.counts.iopath, found.warnings.len()), (0, 1));

    let found = delays(
        &input,
        top,
        "(DELAY (ABSOLUTE (IOPATH a[0] y[0] (2)) (IOPATH a[1] y[1] (3))))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    let arc = |bit| found.path(id).arc((a, bit), (y, bit)).delay[T];
    assert_eq!((arc(0), arc(1)), (Some(2_000), Some(3_000)));
    assert_eq!(found.path(id).delay[T], Some(1_000));
}

/// SDF 3.0 §4-2: a name is looked up in the scope its path reaches, and
/// every entry of a cell without an instance is reported where it stands.
#[test]
fn names_are_looked_up_in_the_scope_the_path_reaches() {
    let input =
        design("`timescale 1ps/1ps\nmodule top; wire x; if (1) begin : G wire x; end endmodule\n");
    let top = instance(&input, "top");
    let cell = |instance: &str, delays: &str| {
        let file = read_clean(&format!(
            "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
             (CELL (CELLTYPE \"top\") (INSTANCE {instance})\n(DELAY (ABSOLUTE {delays}))))\n"
        ));
        annotate(&input, &file, top, Corner::Typ)
    };
    let found = cell("", "(NETDELAY G.x (9))");
    assert_eq!(found.warnings, []);
    let block = input
        .design
        .object(found.interconnects[0].load.object)
        .scope;
    assert_ne!(Some(block), input.design.instance(top).scope);

    let found = cell("nowhere", "(NETDELAY x (1))\n(NETDELAY x (2))");
    let lines: Vec<usize> = warnings(&found).iter().map(|found| found.0).collect();
    assert_eq!(lines, [3, 4]);
}

/// A select of a connection is the bit elaboration evaluates.
#[test]
fn an_interconnect_follows_constant_index_expressions() {
    let design = design(
        "`timescale 1ps/1ps\nmodule gate (output wire y, input wire a); assign y = a; endmodule\n\
         module top; parameter IDX = 0; wire [1:0] w; wire other;\n\
         gate d (.y(w[1]), .a(other)); gate l (.y(), .a(w[IDX+1])); endmodule\n",
    );
    let top = instance(&design, "top");
    let file = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)\n\
         (CELL (CELLTYPE \"top\") (INSTANCE)\n\
         (DELAY (ABSOLUTE (INTERCONNECT d.y l.a (() (2) (3)))))))\n",
    );
    let found = annotate(&design, &file, top, Corner::Typ);
    assert_eq!(found.warnings, []);
    let wire = &found.interconnects[0];
    assert_eq!((wire.reject[T], wire.error[T]), (Some(2_000), Some(3_000)));
}

/// A `LABEL` increments the value of its corner, and a signed limit keeps
/// its low bits.
#[test]
fn design_values_keep_their_corner_and_sign() {
    let (design, top, u) = gate("specify specparam D = 1:2:3; (en => y[0]) = D; endspecify");
    for (corner, expected) in [(Corner::Min, 6), (Corner::Typ, 7), (Corner::Max, 8)] {
        let found = delays(&design, top, "(LABEL (INCREMENT (D (5))))", corner);
        let id = path(&design, u, "(en");
        assert_eq!(found.path(id).delay[T], Some(expected * 1_000));
    }

    let (design, top, u) =
        gate("specify $setuphold(posedge en, a[0], -64'sd1, 64'sd3); endspecify");
    let found = delays(&design, top, "", Corner::Typ);
    let limits = &found.check(check(&design, u, "$setuphold")).limits;
    assert_eq!(limits, &[Some(-1_000), Some(3_000)]);
}

/// A `LABEL` increments the value the declaration gives the specparam at each
/// corner: a stream is left-justified in the range at the minimum and the
/// maximum too (IEEE 1800-2017 §11.4.14, §6.20.5), so adding zero keeps the
/// delays of the design.
#[test]
fn an_increment_starts_from_the_converted_value_at_each_corner() {
    for declared in [
        "specparam [15:0] D = {>>{(8'd1:8'd2:8'd3)}};",
        "localparam string S = (8'd1:8'd2:8'd3); specparam [15:0] D = {>>{S}};",
    ] {
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&format!(
            "`timescale 1ps/1ps\nmodule gate (output wire y, input wire a);\n\
                 {declared}\nspecify (a => y) = D; endspecify\nendmodule\n\
                 module top; wire y, a; gate u (.y(y), .a(a)); endmodule\n"
        ));
        assert!(parse.is_ok(), "{}", parse.render("t.sv"));
        let design = elaborate_for_sdf(vec![SourceFile::new("t.sv", parse)], None);
        assert!(!design.has_errors(), "{}", design.render());
        let top = instance(&design, "top");
        let id = path(&design, instance(&design, "top.u"), "(a => y)");
        for (corner, units) in [(Corner::Min, 256), (Corner::Typ, 512), (Corner::Max, 768)] {
            for (labels, expected) in [
                ("", units),
                ("(LABEL (INCREMENT (D (0))))", units),
                ("(LABEL (INCREMENT (D (1))))", units + 1),
            ] {
                let found = delays(&design, top, labels, corner);
                assert_eq!(found.warnings, [], "{declared} {labels}");
                assert_eq!(
                    found.path(id).delay[T],
                    Some(expected * 1_000),
                    "{declared} {labels} {corner:?}"
                );
            }
        }
    }
}

/// SDF 3.0 §3-28: an edge of an entry is not met by the opposite one of an
/// edge list.
#[test]
fn an_opposite_edge_does_not_match_an_edge_list() {
    let (design, top, u) = gate("specify $width(edge [01] en, 3); endspecify");
    for (edge, expected, warned) in [("negedge", 3, 1), ("posedge", 9, 0)] {
        let found = delays(
            &design,
            top,
            &format!("(TIMINGCHECK (WIDTH ({edge} en) (9)))"),
            Corner::Typ,
        );
        assert_eq!(found.warnings.len(), warned, "{edge}");
        let limits = &found.check(check(&design, u, "$width")).limits;
        assert_eq!(limits, &[Some(expected * 1_000)]);
    }
}

/// IEEE 1364-2001 §16.5: an increment adds to the limits a percentage gave.
#[test]
fn an_increment_adds_to_percentage_limits() {
    let (design, top, u) = gate("specify (en => y[0]) = 10; endspecify");
    let found = delays(
        &design,
        top,
        "(DELAY (PATHPULSEPERCENT (50) (70)) (INCREMENT (IOPATH en y[0] (() (1) (1)))))",
        Corner::Typ,
    );
    assert_eq!(found.warnings, []);
    let timing = found.path(path(&design, u, "(en"));
    assert_eq!(
        (timing.reject[T], timing.error[T]),
        (Some(6_000), Some(8_000))
    );
}

/// A keyword counted in the text of a file by its opening parenthesis and
/// the character after it, independent of the reader and of the annotator.
fn keyword_count(text: &str, keyword: &str) -> usize {
    let needle = format!("({keyword}");
    text.match_indices(&needle)
        .filter(|(at, _)| {
            text[*at + needle.len()..]
                .chars()
                .next()
                .is_some_and(|next| next.is_whitespace() || next == '(')
        })
        .count()
}

const CORPUS: [(&str, &str, usize, usize, usize, usize); 4] = [
    ("gate-bank", "bank_gate", 1536, 1280, 256, 256),
    ("gate-counter", "counter_gate", 24, 20, 4, 4),
    ("gate-johnson", "johnson_gate", 13, 9, 4, 4),
    ("gate-shift", "shift_gate", 23, 15, 4, 4),
];

fn corpus(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../corpus/designs")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The four gate-level designs of the corpus annotate with no warning, and
/// the entries of each kind that annotate equal a count made from the text
/// of the files.
#[test]
fn the_corpus_designs_annotate_without_a_warning() {
    for (directory, base, iopath, interconnect, setup, width) in CORPUS {
        let text = format!(
            "{}\n{}",
            corpus("gates.v"),
            corpus(&format!("{directory}/{base}.v"))
        );
        let input = design(&text);
        let design = &input.design;
        let top = design
            .roots()
            .iter()
            .copied()
            .find(|root| design.instance_path(*root) == base)
            .unwrap();
        let sdf = corpus(&format!("{directory}/{base}.sdf"));
        let found = annotate(&input, &read_clean(&sdf), top, Corner::Typ);
        assert_eq!(found.warnings, [], "{directory}");
        assert_eq!(found.counts.iopath, iopath, "{directory}");
        assert_eq!(found.counts.interconnect, interconnect, "{directory}");
        assert_eq!(found.counts.setup, setup, "{directory}");
        assert_eq!(found.counts.width, width, "{directory}");
        assert_eq!(keyword_count(&sdf, "IOPATH"), iopath, "{directory}");
        assert_eq!(
            keyword_count(&sdf, "INTERCONNECT"),
            interconnect,
            "{directory}"
        );
        assert_eq!(keyword_count(&sdf, "SETUP"), setup, "{directory}");
        assert_eq!(keyword_count(&sdf, "WIDTH"), width, "{directory}");
        // Every path of the design has its delay from the file: the first
        // `g_dff` of each design takes 80 ps from the clock to `q` rising
        // and 90 ps falling, with a setup limit of 20 ps and a clock width
        // of 100 ps.
        let first_of = |name: &str| {
            design
                .instances()
                .iter()
                .enumerate()
                .map(|(index, _)| InstanceId::from(index as u32))
                .find(|instance| design.def(design.instance(*instance).def).name == name)
                .unwrap()
        };
        let flop = first_of("g_dff");
        let id = path(&input, flop, "(posedge clk =>");
        assert_eq!(
            (found.path(id).delay[T], found.path(id).delay[F]),
            (Some(80_000), Some(90_000)),
            "{directory}"
        );
        assert_eq!(
            found.check(check(&input, flop, "$setup")).limits,
            [Some(20_000)],
            "{directory}"
        );
        assert_eq!(
            found.check(check(&input, flop, "$width")).limits,
            [Some(100_000)],
            "{directory}"
        );
    }
}

/// What Icarus Verilog prints for a change of `signal`: the time of each line
/// that ends with `signal=value`, for the values 0 and 1.
fn icarus_times(
    icarus: &std::path::Path,
    work: &Scratch,
    name: &str,
    signal: &str,
    interconnect: bool,
) -> (Vec<i64>, String, String) {
    let model = work.path().join(format!("{name}.vvp"));
    let mut command = Command::new(icarus);
    command.args(["-g2012", "-gspecify", "-o"]).arg(&model);
    if interconnect {
        command.arg("-ginterconnect");
    }
    let build = command
        .arg(work.path().join(format!("{name}.v")))
        .output()
        .expect("run Icarus");
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    assert!(build.status.success(), "{stderr}");
    let run = Command::new("vvp")
        .arg(&model)
        .current_dir(work.path())
        .output()
        .expect("run vvp");
    let log = String::from_utf8_lossy(&run.stdout).into_owned();
    let times = log
        .lines()
        .filter(|line| {
            line.ends_with(&format!("{signal}=0")) || line.ends_with(&format!("{signal}=1"))
        })
        .filter_map(|line| {
            line.split_whitespace()
                .next()
                .and_then(|time| time.parse().ok())
        })
        .collect();
    (times, log, stderr)
}

/// The delays of single cells against the times Icarus Verilog 13.0 shows
/// for the same netlist and SDF: rise and fall, a conditional path and an
/// interconnect. Icarus reports the timing checks as unsupported, so the
/// checks rest on the clause-cited tests above.
#[test]
fn the_delays_of_single_cells_match_what_icarus_shows() {
    let references = references();
    let Some((_, icarus, version)) = references.iter().find(|(name, _, _)| *name == "iverilog")
    else {
        return;
    };
    let work = Scratch::new("iapyx-sdf", "single-cells");
    let cell = "`timescale 1ps/1ps
module dffc (output reg q, input wire d, input wire clk, input wire en);
    always @(posedge clk) q <= d;
    specify
        if (en) (clk => q) = (0, 0);
        ifnone (clk => q) = (0, 0);
    endspecify
endmodule
module top;
    reg clk = 0, d = 0, en = 1;
    wire q;
    dffc u (.q(q), .d(d), .clk(clk), .en(en));
    always #1000 clk = ~clk;
    always @(q) $display(\"%0t q=%b\", $time, q);
    initial begin
        $timeformat(-12, 0, \" ps\", 0);
        $sdf_annotate(\"cells.sdf\", u);
        #200 d = 1;
        #2000 d = 0;
        #2000 $finish;
    end
endmodule
";
    let sdf = "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)
  (CELL (CELLTYPE \"dffc\") (INSTANCE)
    (DELAY (ABSOLUTE
      (COND en (IOPATH clk q (80) (90)))
      (CONDELSE (IOPATH clk q (70) (75)))))))
";
    std::fs::write(work.path().join("cells.v"), cell).unwrap();
    std::fs::write(work.path().join("cells.sdf"), sdf).unwrap();
    let (times, log, _) = icarus_times(icarus, &work, "cells", "q", false);
    // Icarus Verilog 13.0 applies the delay of no `COND` or `CONDELSE`
    // entry to an `if` or an `ifnone` path (probed 2026-12-28): both
    // transitions show at the clock edge, 1000 ps and 3000 ps. The standard
    // annotates them (SDF 3.0 §3-20; IEEE 1364-2001 §16.2.1), and so does
    // iapyx: 80 ps and 90 ps after the edge.
    assert_eq!(times, [1000, 3000], "Icarus Verilog {version}: {log}");
    let elaborated = design(cell);
    let u = instance(&elaborated, "top.u");
    let found = annotate(&elaborated, &read_clean(sdf), u, Corner::Typ);
    assert_eq!(found.warnings, []);
    let conditional = found.path(path(&elaborated, u, "if (en)"));
    assert_eq!(
        (conditional.delay[T], conditional.delay[F]),
        (Some(80_000), Some(90_000))
    );
    let ifnone = found.path(path(&elaborated, u, "ifnone"));
    assert_eq!(
        (ifnone.delay[T], ifnone.delay[F]),
        (Some(70_000), Some(75_000))
    );

    // Rise and fall through an interconnect: with `-ginterconnect`, Icarus
    // shows the output of the load 30 ps and 35 ps after the input, the
    // interconnect delay and the path delay of the load together.
    let chain = "`timescale 1ps/1ps
module drv (output wire y, input wire a);
    assign y = a;
    specify (a => y) = (0); endspecify
endmodule
module ld (output wire y, input wire a);
    assign y = ~a;
    specify (a => y) = (0); endspecify
endmodule
module top;
    reg a = 0;
    wire y, w;
    drv d (.y(w), .a(a));
    ld l (.y(y), .a(w));
    always @(y) $display(\"%0t y=%b\", $time, y);
    initial begin
        $timeformat(-12, 0, \" ps\", 0);
        $sdf_annotate(\"chain.sdf\", top);
        #100 a = 1;
        #1000 a = 0;
        #1000 $finish;
    end
endmodule
";
    let sdf = "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER .) (TIMESCALE 1ps)
  (CELL (CELLTYPE \"top\") (INSTANCE)
    (DELAY (ABSOLUTE (INTERCONNECT d.y l.a (20) (25)))))
  (CELL (CELLTYPE \"drv\") (INSTANCE d) (DELAY (ABSOLUTE (IOPATH a y (1) (1)))))
  (CELL (CELLTYPE \"ld\") (INSTANCE l) (DELAY (ABSOLUTE (IOPATH a y (10) (10)))))
)
";
    std::fs::write(work.path().join("chain.v"), chain).unwrap();
    std::fs::write(work.path().join("chain.sdf"), sdf).unwrap();
    let (times, log, _) = icarus_times(icarus, &work, "chain", "y", true);
    assert_eq!(times, [35, 131, 1136], "Icarus Verilog {version}: {log}");
    let elaborated = design(chain);
    let top = instance(&elaborated, "top");
    let found = annotate(&elaborated, &read_clean(sdf), top, Corner::Typ);
    assert_eq!(found.warnings, []);
    let of = |name: &str| found.path(path(&elaborated, instance(&elaborated, name), "(a => y)"));
    let (driver, load) = (of("top.d"), of("top.l"));
    let interconnect = &found.interconnects[0];
    let total = |index: usize| {
        driver.delay[index].unwrap()
            + interconnect.delay[index].unwrap()
            + load.delay[index].unwrap()
    };
    assert_eq!((total(T), total(F)), (31_000, 36_000));
    // Icarus scales an annotated value by the time unit of the module it
    // lands on, not by the `TIMESCALE` of the file (SDF 3.0 §3-7); the two
    // agree here, as the modules are in picoseconds.
}
