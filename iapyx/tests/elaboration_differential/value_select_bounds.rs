//! Packed selects in assignment values (IEEE 1800-2017 §11.5.1, §13.4.3).

use super::*;

/// Run one assignment per file so another error cannot hide its verdict.
fn check(work: &Scratch, addend: &str, select: &str, error: Option<&str>) {
    let source = format!(
        "module top;
  int d;
  logic [7:0] v;
  function automatic int f(input int x);
    f = x + {addend};
  endfunction
  initial d = v[{select}];
endmodule
"
    );
    let path = work.path().join("top.sv");
    fs::write(&path, &source).unwrap();
    for (name, _, version) in references() {
        let (accepted, stderr) = read_by(name, Language::SystemVerilog, &path);
        assert_eq!(accepted, error.is_none(), "{version}\n{source}{stderr}");
    }

    let run = Command::new(env!("CARGO_BIN_EXE_iapyx"))
        .current_dir(work.path())
        .arg("top.sv")
        .output()
        .unwrap();
    let stderr = String::from_utf8(run.stderr).unwrap();
    assert_eq!(
        run.status.code(),
        Some(i32::from(error.is_some())),
        "{source}{stderr}"
    );
    assert!(run.stdout.is_empty(), "{source}");
    if let Some(at) = error {
        assert_eq!(stderr.lines().count(), 1, "{source}{stderr}");
        assert!(
            stderr.starts_with(&format!(
                "top.sv:{at}: error: `d` is a variable: a constant expression"
            )),
            "{source}{stderr}"
        );
    } else {
        assert!(stderr.is_empty(), "{source}{stderr}");
    }
}

#[test]
fn only_the_bounds_and_width_require_a_constant_call() {
    let work = Scratch::new("iapyx-elab", "value-select-call");
    for select in ["f(0)", "f(0) +: 2", "f(0) -: 2"] {
        check(&work, "d", select, None);
    }
    for select in ["f(0):0", "3:f(0)", "2 +: f(0)", "3 -: f(0)"] {
        check(&work, "2", select, None);
        check(&work, "d", select, Some("5:13"));
    }
    // A type query needs no value. Two calls that read the same variable
    // in the function body identify just one offending source location.
    check(&work, "d", "$bits(f(0))-30:0", None);
    check(&work, "d", "f(0):f(0)", Some("5:13"));
}

#[test]
fn a_long_bound_or_width_still_requires_a_constant_operand() {
    let work = Scratch::new("iapyx-elab", "value-select-chain");
    for tail in [String::new(), "+0".repeat(200)] {
        check(&work, "d", &format!("2{tail}:0"), None);
        check(&work, "d", &format!("2 +: 2{tail}"), None);
        check(&work, "d", &format!("d{tail}:0"), Some("7:17"));
        check(&work, "d", &format!("2 +: d{tail}"), Some("7:22"));
    }
    let tail = "+0".repeat(200);
    check(&work, "d", &format!("f(0) +: 2{tail}"), None);
    check(&work, "d", &format!("2 +: f(0){tail}"), Some("5:13"));
}
