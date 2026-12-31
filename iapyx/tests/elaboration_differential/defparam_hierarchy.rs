//! The enclosing generate block instance or instance-array element limits
//! a defparam's reach (IEEE 1364-2005 §12.2.1 and IEEE 1800-2017 §23.10.1).

use super::*;

const LEAF: &str = r#"module leaf #(parameter N=0);
  initial $display("%m N=%0d", N);
endmodule
"#;

fn check_warnings(source: &str, language: Language, assignment: &str, boundaries: &[&str]) {
    let found = elaborate(vec![SourceFile::new("top.v", language.parse(source))], None);
    assert_eq!(
        found.diagnostics.len(),
        boundaries.len(),
        "{}",
        found.render()
    );
    for boundary in boundaries {
        let reason = format!("outside the hierarchy of `{boundary}`");
        assert!(
            found.diagnostics.iter().any(|diagnostic| {
                diagnostic.severity == Severity::Warning
                    && diagnostic.code == Code::Parameter
                    && diagnostic.message.contains(&reason)
                    && diagnostic
                        .loc
                        .and_then(|at| found.design.sources().text(at))
                        == Some(assignment)
            }),
            "{language:?}: {}",
            found.render()
        );
    }
}

// Each instance prints its N. Icarus applies some cross-hierarchy overrides.
fn check_case(
    work: &Path,
    source: &str,
    assignment: &str,
    boundaries: &[&str],
    values: &[(&str, i32, i32)],
    verilator_error: Option<&str>,
) {
    let file = work.join("top.v");
    let refs = references();
    fs::write(&file, source).unwrap();
    let (expected, icarus): (Vec<_>, Vec<_>) = values
        .iter()
        .map(|(path, ours, theirs)| (format!("{path} N={ours}"), format!("{path} N={theirs}")))
        .unzip();
    for (language, generation) in [
        (Language::Verilog2005, "-g2005"),
        (Language::SystemVerilog, "-g2012"),
    ] {
        assert_eq!(ours(source, language).unwrap(), expected, "{source}");
        check_warnings(source, language, assignment, boundaries);
        for (simulator, _, version) in &refs {
            if *simulator == "iverilog" {
                let output = run_iverilog_as(generation, &file, work, 0).unwrap();
                assert_eq!(lines(&output), icarus, "{version}: {source}");
            } else {
                let (ok, message) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, language),
                    &file,
                    &work.join("top.vvp"),
                );
                if let Some(reason) = verilator_error {
                    assert!(!ok && message.contains(reason), "{version}: {message}");
                } else {
                    assert!(ok, "{version}: {message}");
                }
            }
        }
    }
}

#[test]
fn defparams_stay_within_their_generate_block_or_array_element() {
    let work = Scratch::new("iapyx-elab", "defparam-hierarchy");
    let writer = "module writer; defparam top.N=5; endmodule";
    for (declarations, items, boundaries) in [
        ("", "if (1) begin : g defparam top.N=5; end", &["top.g"][..]),
        (writer, "writer w[1:0]();", &["top.w[0]", "top.w[1]"]),
        (writer, "if (1) begin : g writer w(); end", &["top.g"]),
        (
            "",
            "parameter EN=0; defparam top.EN=1;
              if (EN) begin : g defparam top.N=5; end",
            &["top.g"],
        ),
    ] {
        let source = format!(
            r#"{declarations}
module top;
  parameter N=0;
  {items}
  initial $display("%m N=%0d", N);
endmodule
"#
        );
        check_case(
            work.path(),
            &source,
            "top.N=5",
            boundaries,
            &[("top", 0, 0)],
            Some("Internal Error"),
        );
    }
    for (modules, assignment, boundary, instances) in [
        (
            "module top;
  genvar i;
  for (i=0; i<2; i=i+1) begin : g
    leaf w();
    if (i==0) begin : k defparam top.g[1].w.N=5; end
  end
endmodule",
            "top.g[1].w.N=5",
            "top.g[0].k",
            ["top.g[0].w", "top.g[1].w"],
        ),
        (
            "module drv; defparam top.w[1].u.N=5; endmodule
module writer; drv d(); endmodule
module other; leaf u(); endmodule
module top; writer w0[0:0](); other w[1:0](); endmodule",
            "top.w[1].u.N=5",
            "top.w0[0]",
            ["top.w[0].u", "top.w[1].u"],
        ),
    ] {
        let source = format!("{LEAF}{modules}");
        check_case(
            work.path(),
            &source,
            assignment,
            &[boundary],
            &[(instances[0], 0, 0), (instances[1], 0, 5)],
            Some("Unsupported: defparam with arrayed instance"),
        );
    }
    check_case(
        work.path(),
        &format!(
            "{LEAF}
module writer; leaf u(); defparam u.N=5; endmodule
module top;
  writer w[1:0]();
  if (1) begin : g leaf u(); defparam u.N=5; end
endmodule"
        ),
        "u.N=5",
        &[],
        &[
            ("top.g.u", 5, 5),
            ("top.w[0].u", 5, 5),
            ("top.w[1].u", 5, 5),
        ],
        None,
    );
}

#[test]
fn each_instance_of_the_same_declaration_has_its_own_boundary() {
    let work = Scratch::new("iapyx-elab", "defparam-same-declaration");
    for (modules, assignment, boundary, values) in [
        (
            "module writer #(parameter P=5); leaf u(); defparam w[0].u.N=P; endmodule
module top; writer w[1:0](); defparam w[0].P=3; endmodule",
            "w[0].u.N=P",
            "top.w[1]",
            [("top.w[0].u", 3, 5), ("top.w[1].u", 0, 0)],
        ),
        (
            "module top;
  genvar i;
  for (i=0; i<2; i=i+1) begin : g leaf u(); defparam g[0].u.N=3+i; end
endmodule",
            "g[0].u.N=3+i",
            "top.g[1]",
            [("top.g[0].u", 3, 4), ("top.g[1].u", 0, 0)],
        ),
    ] {
        check_case(
            work.path(),
            &format!("{LEAF}{modules}"),
            assignment,
            &[boundary],
            &values,
            Some("Unsupported: defparam with arrayed instance"),
        );
    }
}

#[test]
fn a_rooted_defparam_is_checked_in_the_scope_where_it_is_written() {
    let source = format!(
        r#"{LEAF}module top;
  parameter EN=0, N=0;
  defparam top.EN=1;
  if (EN) begin : g
    leaf u();
    defparam $root.top.g.u.N=7, $root.top.N=5;
  end
  initial $display("%m N=%0d", N);
endmodule"#
    );
    let language = Language::SystemVerilog;
    assert_eq!(ours(&source, language).unwrap(), ["top N=0", "top.g.u N=7"]);
    check_warnings(&source, language, "$root.top.N=5", &["top.g"]);
}

#[test]
fn writers_sharing_a_boundary_are_each_warned_once() {
    let work = Scratch::new("iapyx-elab", "defparam-shared-boundary");
    let source = |items: &str| {
        format!(
            r#"module writer;
  defparam top.N = 5;
endmodule
module top;
  parameter N = 0;
  {items}
  initial $display("%m N=%0d", N);
endmodule
"#
        )
    };
    // The second case enables the block on a later pass.
    for items in [
        "if (1) begin : g writer a(); writer b(); end",
        "parameter EN = 0; defparam top.EN = 1;
  if (EN) begin : g writer a(); writer b(); end",
    ] {
        check_case(
            work.path(),
            &source(items),
            "top.N = 5",
            // Each entry is the boundary, then the instance that writes.
            &["top.g` from `top.g.a", "top.g` from `top.g.b"],
            &[("top", 0, 0)],
            Some("Internal Error"),
        );
    }
}
