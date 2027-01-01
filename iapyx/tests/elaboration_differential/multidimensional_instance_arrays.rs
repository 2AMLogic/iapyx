//! An instance array of several dimensions (IEEE 1800 §23.3.2, §23.3.3.5,
//! §23.6): the names of its elements and reads through them.

use super::*;

/// Arrays of two and of three dimensions, each element printing its own
/// name and the bit of a scalar actual, then hierarchical reads of some.
const PROGRAM: &str = r#"module m(input a); reg [3:0] r; initial begin r = {3'b101, a}; $display("%m %b", a); end endmodule
module top;
  wire one = 1'b1;
  m u[1:0][0:2](one);
  m v[2][1][2](.a(1'b0));
  initial #1 $display("%b %b %b", u[1][2].a, v[1][0][1].r, u[0][1].r[3]);
endmodule
"#;

/// What Verilator prints for [`PROGRAM`], sorted as [`lines`] sorts them.
const PRINTED: [&str; 11] = [
    "1 1010 1",
    "top.u[0][0] 1",
    "top.u[0][1] 1",
    "top.u[0][2] 1",
    "top.u[1][0] 1",
    "top.u[1][1] 1",
    "top.u[1][2] 1",
    "top.v[0][0][0] 0",
    "top.v[0][0][1] 0",
    "top.v[1][0][0] 0",
    "top.v[1][0][1] 0",
];

/// Elaboration gives each element of an instance array of several
/// dimensions a scope named with one index for each, as Verilator does.
/// Icarus Verilog 13.0 refuses such an array, `Multi-dimensional arrays of
/// instances are not yet supported`. Measured on 2027-01-01 with Icarus
/// Verilog 13.0 and the unpinned local 5.050 build of Verilator; the run of
/// the pinned 5.054 is the `pinned-oracles` job's.
#[test]
fn a_multidimensional_instance_array_has_the_names_verilator_gives_it() {
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for line in &PRINTED[1..] {
        let (path, _) = line.split_once(' ').expect("a path and a bit");
        assert!(found.design.find(path).is_some(), "{path}");
    }

    let work = Scratch::new("iapyx-elab", "multidimensional-instance-arrays");
    let source = work.path().join("case0.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (simulator, _, version) in references() {
        match simulator {
            "iverilog" => assert!(
                run_iverilog(&source, work.path(), 0).is_err(),
                "{simulator} {version} now reads the program; compare it"
            ),
            _ => {
                let printed = run_verilator(&source, work.path(), 0)
                    .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
                assert_eq!(lines(&printed), PRINTED, "{simulator} {version}: {printed}");
            }
        }
    }
}

/// Elaborates `program`, which neither reference reads, and holds that each
/// still refuses it.
fn read_by_elaboration_alone(name: &str, program: &str) -> iapyx::elab::Elaborated {
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());

    let work = Scratch::new("iapyx-elab", name);
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in references() {
        let printed = match simulator {
            "iverilog" => run_iverilog(&source, work.path(), 0),
            _ => run_verilator(&source, work.path(), 0),
        };
        assert!(
            printed.is_err(),
            "{simulator} {version} now reads the program; compare it"
        );
    }
    found
}

/// A vector actual is split over every element of an instance array of
/// several dimensions (IEEE 1800 §23.3.3.5), where Verilator counts the
/// elements of one dimension and refuses the connection, and Icarus Verilog
/// 13.0 refuses the array. Measured on 2027-01-01 as above.
#[test]
fn a_vector_split_over_a_multidimensional_instance_array_is_refused_by_both_references() {
    let found = read_by_elaboration_alone(
        "multidimensional-instance-array-vector",
        concat!(
            "module m(input a); initial $display(a); endmodule\n",
            "module top; wire [3:0] w = 4'b1000; m u[1:0][0:1](w); endmodule\n",
        ),
    );
    for (element, bit) in [("[1][0]", 3), ("[0][1]", 0)] {
        assert_eq!(
            connections_of(&found, &format!("top.u{element}")),
            [format!("w[{bit}]")]
        );
    }
}

/// A `defparam` reaches an element of an instance array of several
/// dimensions (IEEE 1800 §23.10.1), where neither reference reads the
/// program: Verilator refuses a `defparam` into an array of instances.
/// Measured on 2027-01-01 as above.
#[test]
fn a_defparam_into_a_multidimensional_instance_array_is_refused_by_both_references() {
    let found = read_by_elaboration_alone(
        "multidimensional-instance-array-defparam",
        concat!(
            "module m; parameter P = 0; initial $display(P); endmodule\n",
            "module top; m u[1:0][1:0](); defparam u[1][0].P = 5; endmodule\n",
        ),
    );
    assert!(found.design.find("top.u[1][0].P").is_some());
}
