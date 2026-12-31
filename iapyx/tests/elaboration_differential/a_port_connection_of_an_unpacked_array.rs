use super::*;

const PROGRAM: &str = r#"module leaf(input wire [3:0] a [0:1]); initial #2 $display("%m a=%h%h", a[0], a[1]); endmodule
module drive(output wire [3:0] a [2]); assign a[0] = 4'h7, a[1] = 4'h8; endmodule
module top;
  wire [0:3] a [5:4];
  wire [3:0] rows [2];
  assign a[5] = 1, a[4] = 2;
  assign rows[0] = 3, rows[1] = 4;
  wire [3:0] q [2];
  leaf named(.a(rows));
  leaf short(.a);
  drive out(.a(q));
  initial #2 $display("q=%h%h", q[0], q[1]);
endmodule
"#;

/// An unpacked array connected to an unpacked port of the same shape is
/// connected element by element, left to left (IEEE 1800-2017 §23.3.3.5).
#[test]
fn a_matching_unpacked_connection_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-unpacked");
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());

    let source = work.path().join("case0.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (simulator, _, version) in &references {
        let printed = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            ["q=78", "top.named a=34", "top.short a=12"],
            "{simulator} {version}"
        );
    }
}

/// An unpacked port and its actual agree on their unpacked dimensions and
/// element type, and a packed port takes no unpacked array (IEEE 1800-2017
/// §7.6, §23.3.3.5). Both references refuse each program.
#[test]
fn a_mismatched_unpacked_connection_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-unpacked-mismatch");
    let unpacked = "module leaf(input wire [3:0] a [0:1]); endmodule";
    let packed = "module leaf(input wire [3:0] a); endmodule";
    let cases = [
        (unpacked, "wire [7:0] d;"),
        (unpacked, "wire [3:0] d [3];"),
        (unpacked, "wire [3:0] d [2][2];"),
        (unpacked, "wire [7:0] d [2];"),
        (unpacked, "wire signed [3:0] d [2];"),
        (unpacked, "bit [3:0] d [2];"),
        (packed, "wire [3:0] d [2];"),
    ];
    for (index, (leaf, declaration)) in cases.into_iter().enumerate() {
        let program = format!("{leaf}\nmodule top; {declaration} leaf u(.a(d)); endmodule\n");
        let errors = errors_without_notes(&program, Language::SystemVerilog)
            .expect("the parser reads the program");
        assert_eq!(errors.len(), 1, "{program}: {errors:?}");
        assert_eq!(errors[0].0, place(&program, ".a(d)"), "{program}");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        let model = work.path().join(format!("case{index}.vvp"));
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            assert!(!accepted, "{simulator} {version}: {program}{printed}");
        }
    }
}
