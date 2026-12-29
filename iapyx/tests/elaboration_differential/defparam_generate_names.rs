use super::*;

#[test]
fn defparam_generate_names_select_the_recorded_instances() {
    const SOURCE: &str = r#"module leaf;
  parameter P = 1;
  initial $display("%m P=%0d", P);
endmodule
module host;
  if (1) begin
    leaf u(), v();
    defparam v.P = 5;
  end
  defparam \genblk1 .u.P = 7;
endmodule
module top;
  host h();
  if (1) begin : genblk1 leaf u(); end
  if (1) begin leaf w(); end
  defparam genblk2.w.P = 9;
endmodule
"#;
    // The elaborated value (also Icarus's), and the value Verilator prints.
    let values = [
        ("top.genblk1.u", 7, 1),
        ("top.genblk2.w", 1, 9),
        ("top.h.genblk1.u", 1, 7),
        ("top.h.genblk1.v", 5, 5),
    ];
    let work = Scratch::new("iapyx-elab", "defparam-generate-names");
    let file = work.path().join("top.v");
    fs::write(&file, SOURCE).unwrap();
    let simulators = references();
    for (language, generation, standard) in [
        (Language::Verilog2005, "-g2005", "1364-2005"),
        (Language::SystemVerilog, "-g2012", "1800-2017"),
    ] {
        let found = elaborate(vec![SourceFile::new("top.v", language.parse(SOURCE))], None);
        let [error] = found.diagnostics.as_slice() else {
            panic!("{}", found.render());
        };
        assert_eq!(error.code, Code::Parameter);
        assert_eq!(
            found.design.sources().text(error.loc.unwrap()),
            Some("genblk2")
        );
        for (instance, expected, _) in values {
            let path = format!("{instance}.P");
            let Some(Found::Object(object)) = found.design.find(&path) else {
                panic!("missing parameter {path}");
            };
            let ObjKind::Param { value, .. } = &found.design.object(object).kind else {
                panic!("{path} is not a parameter");
            };
            assert_eq!(*value, Some(Const::int(expected, 32, true)), "{path}");
        }
        for (simulator, _, version) in &simulators {
            let icarus = *simulator == "iverilog";
            let output = if icarus {
                let (ok, warnings) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, language),
                    &file,
                    &work.path().join("check.vvp"),
                );
                assert!(
                    ok && warnings.contains("Scope of genblk2.w.P not found"),
                    "{version}: {warnings}"
                );
                run_iverilog_as(generation, &file, work.path(), 0)
            } else {
                run_verilator_as(Some(standard), &file, work.path(), 0)
            }
            .unwrap_or_else(|error| panic!("{version}: {error}"));
            let expected = values.map(|(instance, icarus_value, verilator_value)| {
                let value = if icarus {
                    icarus_value
                } else {
                    verilator_value
                };
                format!("{instance} P={value}")
            });
            assert_eq!(lines(&output), expected, "{version} {standard}");
        }
    }
}
