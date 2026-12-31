//! Overrides introduced by another round of generate elaboration (IEEE
//! 1364-2005 §12.2.1, §12.4 and IEEE 1800 §23.10.4, §27.4).

use super::*;

#[test]
fn newly_generated_defparams_apply_in_each_iteration_and_instance() {
    let source = r#"module leaf #(parameter P=0);
  initial $display("%m P=%0d", P);
endmodule
module bank #(parameter COUNT=0, BASE=0);
  genvar j;
  generate for (j=0; j<COUNT; j=j+1) begin : word
    leaf u();
    defparam u.P = BASE+j;
  end endgenerate
endmodule
module stage #(parameter LANES=0, BASE=10);
  genvar i;
  generate for (i=0; i<LANES; i=i+1) begin : lane
    bank #(.BASE(BASE+10*i)) b();
    defparam b.COUNT = i+1;
  end endgenerate
endmodule
module element;
  leaf u();
  defparam u.P=70;
endmodule
module rack #(parameter LAST=0);
  element e[0:LAST]();
endmodule
module top;
  stage a(), b(), idle();
  rack r();
  defparam a.LANES=2, b.LANES=1, b.BASE=40, r.LAST=1;
endmodule
"#;
    let expected = [
        "top.a.lane[0].b.word[0].u P=10",
        "top.a.lane[1].b.word[0].u P=20",
        "top.a.lane[1].b.word[1].u P=21",
        "top.b.lane[0].b.word[0].u P=40",
        "top.r.e[0].u P=70",
        "top.r.e[1].u P=70",
    ];
    let work = Scratch::new("iapyx-elab", "generated-defparams");
    let file = work.path().join("top.v");
    fs::write(&file, source).unwrap();
    let references = references();
    for (index, (language, generation, standard)) in [
        (Language::Verilog2005, "-g2005", "1364-2005"),
        (Language::SystemVerilog, "-g2012", "1800-2017"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(ours(source, language).unwrap(), expected, "{language:?}");
        for (simulator, _, version) in &references {
            let output = if *simulator == "iverilog" {
                run_iverilog_as(generation, &file, work.path(), index)
            } else {
                run_verilator_as(Some(standard), &file, work.path(), index)
            }
            .unwrap_or_else(|error| panic!("{version}: {error}"));
            assert_eq!(lines(&output), expected, "{version}, {language:?}");
        }
    }
}

#[test]
fn a_replacement_instance_evaluates_its_own_defparam_target_index() {
    let source = r#"module leaf #(parameter P=0);
  initial $display("%m P=%0d", P);
endmodule
module bank #(parameter I=0); leaf u[1:0](); defparam u[I].P=7; endmodule
module stage #(parameter SELECT=0);
  generate if (SELECT) begin : g bank #(1) b(); end
  else begin : g bank #(0) b(); end endgenerate
endmodule
module top; stage s(); defparam s.SELECT=1; endmodule
"#;
    let expected = ["top.s.g.b.u[0] P=0", "top.s.g.b.u[1] P=7"];
    let work = Scratch::new("iapyx-elab", "replacement-defparam");
    let file = work.path().join("top.v");
    fs::write(&file, source).unwrap();
    let references = references();
    for (language, generation) in [
        (Language::Verilog2005, "-g2005"),
        (Language::SystemVerilog, "-g2012"),
    ] {
        assert_eq!(ours(source, language).unwrap(), expected);
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let output = run_iverilog_as(generation, &file, work.path(), 0).unwrap();
                assert_eq!(lines(&output), expected, "{version}");
            } else {
                let (accepted, message) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, language),
                    &file,
                    &work.path().join("top.vvp"),
                );
                assert!(
                    !accepted && message.contains("Unsupported: defparam with arrayed instance"),
                    "{version}: {message}"
                );
            }
        }
    }
}
