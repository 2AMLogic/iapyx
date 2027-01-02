//! A function input supplies the same array context before and after
//! resolving hierarchical names (IEEE 1800 §10.8, §10.10.2, §13.5.1).

use super::*;

#[test]
fn array_arguments_after_resolution() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "array-arguments-after-resolution");
    let path = work.path().join("top.sv");
    let language = Language::SystemVerilog;
    let concatenation = "module leaf; logic [7:0] x; endmodule
        module top;
          leaf u();
          logic [7:0] x;
          function automatic int f(input int a[2]); return a[0]; endfunction
          int z = f({u.x, x});
        endmodule";
    let literal = r#"module leaf;
          function automatic int f(input byte a[2]); return a[0]; endfunction
        endmodule
        module top;
          leaf u();
          int z = u.f("ab");
        endmodule"#;
    for (source, string) in [(concatenation, false), (literal, true)] {
        let errors = errors_without_notes(source, language).unwrap();
        assert!(errors.is_empty(), "{source}: {errors:?}");
        fs::write(&path, source).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, printed) = read_by(simulator, language, &path);
            if *simulator == "iverilog" {
                assert!(
                    !accepted && printed.contains("Subroutine ports with unpacked dimensions"),
                    "{version}: {printed}"
                );
            } else if string && version.starts_with("Verilator 5.054 ") {
                // 5.050 accepted the literal. The pinned release checks
                // its packed width against the unpacked formal instead.
                assert!(
                    !accepted && printed.contains("Function Argument expects 'byte$[0:1]'"),
                    "{version}: {printed}"
                );
            } else {
                assert!(accepted, "{version}: {source}\n{printed}");
            }
        }
    }
}
