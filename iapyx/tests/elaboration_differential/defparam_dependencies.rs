//! A `defparam` whose value reads a parameter another `defparam` sets
//! (IEEE 1364-2005 §12.2.1; IEEE 1800 §23.10.2): the value is read again
//! once that one is applied, until no value changes, and a cycle of them is
//! a recursive parameter reference. Both references read the chain to its
//! final value. Verilator refuses a `defparam` whose target has no
//! dot, `Unsupported: defparam with no dot`, so it says nothing of a chain
//! written inside one scope or of a cycle; Icarus Verilog 13.0 refuses a
//! cycle with `Recursive parameter reference found involving P`. Where they
//! disagree, `docs/elaboration-coverage/disagreements/` records it.

use super::*;

/// A chain through an instance: `defparam m.P = 7;` in `top`, and in `m`
/// `defparam u.W = R + 1;` reading `R = P + 1`. Both references print the
/// final values, and elaboration gives the same.
#[test]
fn a_chain_of_defparams_through_an_instance_is_read_to_its_final_value() {
    const PROGRAM: &str = concat!(
        "module leaf #(parameter W = 1, parameter V = W * 2);\n",
        "  initial $display(\"%m W=%0d V=%0d\", W, V);\n",
        "endmodule\n",
        "module mid #(parameter P = 1, parameter R = P + 1);\n",
        "  leaf u();\n",
        "  defparam u.W = R + 1;\n",
        "  initial $display(\"%m P=%0d R=%0d\", P, R);\n",
        "endmodule\n",
        "module top;\n",
        "  mid m();\n",
        "  defparam m.P = 7;\n",
        "endmodule\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "defparam-chain");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (language, generation)) in [
        (Language::Verilog2005, "-g2005"),
        (Language::SystemVerilog, "-g2012"),
    ]
    .into_iter()
    .enumerate()
    {
        let ours = ours(PROGRAM, language).expect("elaboration reads the program");
        assert_eq!(ours, ["top.m P=7 R=8", "top.m.u W=9 V=18"], "{language:?}");
        let standard = match language {
            Language::Verilog2005 => "1364-2005",
            Language::SystemVerilog => "1800-2017",
        };
        for (simulator, _, version) in &references {
            let reference = if *simulator == "iverilog" {
                run_iverilog_as(generation, &source, work.path(), index)
            } else {
                run_verilator_as(Some(standard), &source, work.path(), index)
            }
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&reference), ours, "{simulator} {version}");
        }
    }
}

/// When the enclosing instance and its child share a name, `u.P` targets
/// the child. Icarus Verilog follows the chain one level at a time.
#[test]
fn a_defparam_chain_with_repeated_instance_names_matches_icarus_verilog() {
    const PROGRAM: &str = r#"module m3;
  parameter P = 0;
  initial $display("%m P=%0d", P);
endmodule
module m2;
  parameter P = 0;
  m3 u();
  defparam u.P = P + 1;
  initial $display("%m P=%0d", P);
endmodule
module m1;
  parameter P = 0;
  m2 u();
  defparam u.P = P + 1;
  initial $display("%m P=%0d", P);
endmodule
module m0;
  parameter P = 0;
  m1 u();
  defparam u.P = P + 1;
  initial $display("%m P=%0d", P);
endmodule
module top;
  m0 u0();
  defparam u0.P = 1;
endmodule
"#;
    let icarus = references()
        .into_iter()
        .find(|(simulator, _, _)| *simulator == "iverilog");
    let work = Scratch::new("iapyx-elab", "defparam-repeated-instance-name");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (language, generation)) in [
        (Language::Verilog2005, "-g2005"),
        (Language::SystemVerilog, "-g2012"),
    ]
    .into_iter()
    .enumerate()
    {
        let ours = ours(PROGRAM, language).expect("elaboration reads the program");
        assert_eq!(
            ours,
            [
                "top.u0 P=1",
                "top.u0.u P=2",
                "top.u0.u.u P=3",
                "top.u0.u.u.u P=4"
            ],
            "{language:?}"
        );
        if let Some((_, _, version)) = &icarus {
            let reference = run_iverilog_as(generation, &source, work.path(), index)
                .unwrap_or_else(|error| panic!("{version}: {error}"));
            assert_eq!(lines(&reference), ours, "{version}, {language:?}");
        }
    }
}

/// A chain inside one scope, `defparam P = 7;` read by `defparam u1.W = P + 1;`,
/// through a loop generate block and into a branch the defparams create:
/// Icarus Verilog 13.0 prints the final values, as elaboration reads them.
/// Verilator refuses the program for the `defparam` without a dot.
#[test]
fn a_chain_inside_a_scope_settles_as_icarus_verilog_reads_it() {
    const PROGRAM: &str = concat!(
        "module leaf #(parameter W = 1);\n",
        "  initial $display(\"%m W=%0d\", W);\n",
        "endmodule\n",
        "module top;\n",
        "  parameter P = 1, Q = 10;\n",
        "  leaf u1(), u2();\n",
        "  genvar i;\n",
        "  for (i = 0; i < 2; i = i + 1) begin : g\n",
        "    leaf u();\n",
        "    defparam u.W = P + i;\n",
        "  end\n",
        "  if (P > 5) begin : h leaf u3(); end\n",
        "  defparam u1.W = P + 1;\n",
        "  defparam u2.W = Q + P;\n",
        "  defparam h.u3.W = 3;\n",
        "  defparam P = 7;\n",
        "  defparam Q = P;\n",
        "endmodule\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "defparam-settle");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (language, generation)) in [
        (Language::Verilog2005, "-g2005"),
        (Language::SystemVerilog, "-g2012"),
    ]
    .into_iter()
    .enumerate()
    {
        let ours = ours(PROGRAM, language).expect("elaboration reads the program");
        assert_eq!(
            ours,
            [
                "top.g[0].u W=7",
                "top.g[1].u W=8",
                "top.h.u3 W=3",
                "top.u1 W=8",
                "top.u2 W=14",
            ],
            "{language:?}"
        );
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let reference = run_iverilog_as(generation, &source, work.path(), index)
                    .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
                assert_eq!(lines(&reference), ours, "{simulator} {version}");
                continue;
            }
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(
                simulator,
                &reference_flags(simulator, language),
                &source,
                &model,
            );
            assert!(
                !accepted && printed.contains("Unsupported: defparam with no dot"),
                "{simulator} {version} reads the program otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
}

/// A cycle of defparams is refused by Icarus Verilog 13.0 with
/// `Recursive parameter reference found involving P`, and elaboration
/// reports each defparam of the cycle as a recursive parameter reference.
/// Verilator refuses the `defparam` without a dot before it says
/// anything of the cycle.
#[test]
fn a_cycle_of_defparams_is_refused_as_icarus_verilog_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "defparam-cycle");
    for (index, (source, names)) in [
        (
            concat!(
                "module top;\n",
                "  parameter P = 1;\n",
                "  initial $display(\"P=%0d\", P);\n",
                "  defparam P = P + 1;\n",
                "endmodule\n",
            ),
            &["P"][..],
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P = 1, Q = 2;\n",
                "  initial $display(\"P=%0d Q=%0d\", P, Q);\n",
                "  defparam P = Q + 1;\n",
                "  defparam Q = P + 1;\n",
                "endmodule\n",
            ),
            &["P", "Q"][..],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let file = work.path().join(format!("cycle{index}.sv"));
        fs::write(&file, source).expect("the source");
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let reported = errors_without_notes(source, language).expect("the source parses");
            let expected: Vec<(String, String)> = names
                .iter()
                .enumerate()
                .map(|(cycle, name)| {
                    (
                        format!("{}:12", 4 + cycle),
                        format!(
                            "`{name}` is defined in terms of itself: a recursive parameter reference"
                        ),
                    )
                })
                .collect();
            assert_eq!(reported, expected, "{language:?}");
            for (simulator, _, version) in &references {
                let model = work.path().join(format!("cycle{index}.vvp"));
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, language),
                    &file,
                    &model,
                );
                let wanted = match *simulator {
                    "iverilog" => "Recursive parameter reference found involving P",
                    _ => "Unsupported: defparam with no dot",
                };
                assert!(
                    !accepted && printed.contains(wanted),
                    "{simulator} {version}, {language:?} reads the program otherwise than \
                     docs/elaboration-coverage.md records; make the record again: {printed}"
                );
            }
        }
    }
}
