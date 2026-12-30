use super::*;

/// The size of a based number drops bits on the left (IEEE 1364-2005
/// §2.5.1). Both references are silent where only the leading zeros of a
/// digit are dropped; Icarus Verilog alone reports a one dropped with them.
#[test]
fn a_one_dropped_from_a_based_digit_is_reported_by_icarus() {
    let work = Scratch::new("iapyx-elab", "one-dropped-from-a-based-digit");
    let source = work.path().join("top.v");
    let model = work.path().join("top.vvp");
    let simulators = references();
    for (literal, value, lost) in [("3'h3", "3", false), ("3'hF", "7", true)] {
        let program = format!(
            "module top;\n  reg [2:0] r;\n  initial begin r = {literal}; \
             $display(\"r=%0d\", r); end\nendmodule\n"
        );
        fs::write(&source, &program).expect("write the source");
        let found = elaborate(
            vec![SourceFile::new(
                "top.v",
                Language::Verilog2005.parse(&program),
            )],
            None,
        );
        assert!(!found.has_errors(), "{}", found.render());
        assert_eq!(!found.diagnostics.is_empty(), lost, "{}", found.render());
        for (simulator, _, version) in &simulators {
            let icarus = *simulator == "iverilog";
            let (accepted, stderr) = reference_stderr(
                simulator,
                &reference_flags(simulator, Language::Verilog2005),
                &source,
                &model,
            );
            assert!(accepted, "{version}, {literal}: {stderr}");
            assert_eq!(
                stderr.contains("truncated"),
                icarus && lost,
                "{version}, {literal}: {stderr}"
            );
            assert!(
                !stderr.contains("WIDTHDIGITS"),
                "{version}, {literal}: {stderr}"
            );
            let output = if icarus {
                run_iverilog_as("-g2005", &source, work.path(), 0)
            } else {
                run_verilator_as(Some("1364-2005"), &source, work.path(), 0)
            }
            .unwrap_or_else(|error| panic!("{version}, {literal}: {error}"));
            assert_eq!(
                lines(&output),
                [format!("r={value}")],
                "{version}, {literal}"
            );
        }
    }
}
