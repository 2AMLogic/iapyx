//! Implicit generate names and escaped identifiers (IEEE 1800-2017 §5.6.1, §27.6).

use super::*;

#[test]
fn escaped_declarations_reserve_implicit_generate_names() {
    let program = r#"module top;
  genvar i;
  generate
    if (1) begin initial $display("%m"); end
    for (i=0; i<2; i=i+1) begin initial $display("%m"); end
    if (1) begin initial $display("%m"); end
  endgenerate
  wire \genblk1 , \genblk01 ;
  task \genblk2 ;
    begin end
  endtask
  reg \genblk3.extra ;
endmodule
"#;
    let work = Scratch::new("iapyx-elab", "escaped-generate-names");
    let path = work.path().join("top.v");
    fs::write(&path, program).unwrap();
    let refs = references();
    for (language, generation) in [
        (Language::Verilog2005, "-g2005"),
        (Language::SystemVerilog, "-g2012"),
    ] {
        assert_eq!(
            ours(program, language).unwrap(),
            [
                "top.genblk001",
                "top.genblk02[0]",
                "top.genblk02[1]",
                "top.genblk3"
            ]
        );
        for (simulator, _, version) in &refs {
            if *simulator == "iverilog" {
                let output = run_iverilog_as(generation, &path, work.path(), 0).unwrap();
                assert_eq!(
                    lines(&output),
                    [
                        "top.genblk001",
                        "top.genblk2[0]",
                        "top.genblk2[1]",
                        "top.genblk3"
                    ],
                    "{version}"
                );
            } else {
                let (ok, diagnostic) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, language),
                    &path,
                    &work.path().join("top.vvp"),
                );
                assert!(
                    !ok && diagnostic.contains("same name as generate block: 'genblk1'")
                        && diagnostic.contains("same name as generate block: 'genblk2'"),
                    "{version}: {diagnostic}"
                );
            }
        }
    }
}
