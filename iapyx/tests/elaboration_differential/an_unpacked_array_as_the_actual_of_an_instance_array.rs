use super::*;

const PROGRAM: &str = r#"module leaf(input [3:0] a); initial #2 $display("%m a=%h", a); endmodule
module drive(input [3:0] a, output [3:0] y); assign y = a; endmodule
module up(input [3:0] a [2]); initial #2 $display("%m a=%h%h", a[0], a[1]); endmodule
module top;
  logic [3:0] asc [0:2], desc [2:0], high [5:7];
  logic [3:0] two [3][2], pair [2];
  logic [7:0] wide [2];
  wire [3:0] q [3];
  initial begin
    asc[0] = 1; asc[1] = 2; asc[2] = 3;
    desc[2] = 4; desc[1] = 5; desc[0] = 6;
    high[5] = 7; high[6] = 8; high[7] = 9;
    two[0][0] = 'ha; two[0][1] = 'hb; two[1][0] = 'hc; two[1][1] = 'hd;
    two[2][0] = 'he; two[2][1] = 'hf;
    pair[0] = 1; pair[1] = 2;
    wide[0] = 8'hab; wide[1] = 8'hcd;
  end
  leaf u[2:0] (.a(asc));
  leaf v[0:2] (.a(desc));
  leaf w[3] (.a(high));
  leaf word[2] (.a(two[1]));
  leaf part[2] (.a(asc[1:2]));
  leaf down[2] (.a(desc[1-:2]));
  leaf narrow[2] (.a(wide));
  up each[3] (.a(two));
  up both[2] (.a(pair));
  drive d[3] (.a(asc), .y(q));
  initial #2 $display("q=%h%h%h", q[0], q[1], q[2]);
endmodule
"#;

/// An unpacked array connected to a port of an array of instances is split
/// by its elements, the left one to the left one, and one with the
/// dimensions of the port is given to each element whole (IEEE 1800-2017
/// §23.3.3.5). Verilator 5.054 reads it so; Icarus Verilog 13.0 refuses the
/// array as an actual. The connections elaboration gives are pinned beside
/// what Verilator prints through them.
#[test]
fn an_unpacked_array_of_an_instance_array_is_split_as_verilator_splits_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-unpacked");
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (instance, actual) in [
        ("u[2]", "asc[0]"),
        ("u[0]", "asc[2]"),
        ("v[0]", "desc[2]"),
        ("v[2]", "desc[0]"),
        ("w[0]", "high[5]"),
        ("w[2]", "high[7]"),
        ("word[0]", "two[1][0]"),
        ("word[1]", "two[1][1]"),
        ("part[0]", "asc[1]"),
        ("part[1]", "asc[2]"),
        ("down[0]", "desc[1]"),
        ("down[1]", "desc[0]"),
        ("narrow[1]", "wide[1]"),
        ("each[2]", "two[2]"),
        ("both[1]", "pair"),
    ] {
        assert_eq!(
            connections_of(&found, &format!("top.{instance}")),
            [actual],
            "{instance}"
        );
    }
    assert_eq!(connections_of(&found, "top.d[0]"), ["asc[0]", "q[0]"]);

    let source = work.path().join("case0.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator == "iverilog" {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join("case0.vvp");
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            assert!(
                !accepted && printed.contains("needs an array index here"),
                "{simulator} {version} reads it now; make the record again: {printed}"
            );
            continue;
        }
        let printed = run_verilator(&source, work.path(), 0)
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            [
                "q=123",
                "top.both[0] a=12",
                "top.both[1] a=12",
                "top.down[0] a=5",
                "top.down[1] a=6",
                "top.each[0] a=ab",
                "top.each[1] a=cd",
                "top.each[2] a=ef",
                "top.narrow[0] a=b",
                "top.narrow[1] a=d",
                "top.part[0] a=2",
                "top.part[1] a=3",
                "top.u[0] a=3",
                "top.u[1] a=2",
                "top.u[2] a=1",
                "top.v[0] a=4",
                "top.v[1] a=5",
                "top.v[2] a=6",
                "top.w[0] a=7",
                "top.w[1] a=8",
                "top.w[2] a=9",
                "top.word[0] a=c",
                "top.word[1] a=d",
            ],
            "{simulator} {version}"
        );
    }
}

/// A dimension before those of the port that is not as long as the array of
/// instances is an error, as is more than one (IEEE 1800-2017 §23.3.3.5).
/// Both references refuse each program.
#[test]
fn an_unpacked_array_of_the_wrong_shape_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-unpacked-shape");
    for (index, (declaration, shape)) in [("d [3]", "[0:2]"), ("d [2][2]", "[0:1][0:1]")]
        .into_iter()
        .enumerate()
    {
        let program = format!(
            "module leaf(input [3:0] a); endmodule\n\
             module top; logic [3:0] {declaration}; leaf u[2] (.a(d)); endmodule\n"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog)
            .expect("the parser reads the program");
        assert_eq!(
            errors,
            [(
                place(&program, ".a(d)"),
                format!(
                    "the port `a` of an instance array of 2 elements takes an actual with no \
                     unpacked dimension, to each element, or with a dimension of 2 elements \
                     before that, split between them, and `d` has `{shape}` (IEEE 1800 \
                     §23.3.3.5)"
                )
            )]
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let message = if *simulator == "iverilog" {
                "needs an array index here"
            } else {
                "leading unpacked dimensions to match the instance array dimensions"
            };
            assert!(
                !accepted && printed.contains(message),
                "{simulator} {version}: {printed}"
            );
        }
    }
}
