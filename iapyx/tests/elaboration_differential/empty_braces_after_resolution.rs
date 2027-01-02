//! Neither a hierarchical operand nor a hierarchical callee gives an
//! empty operand of a vector concatenation an array target (§10.10).

use super::*;

#[test]
fn empty_braces_after_resolution_are_refused_by_both_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "empty-braces-after-resolution");
    let path = work.path().join("top.sv");
    let language = Language::SystemVerilog;
    for body in [
        "task automatic t(); int z = {u.x, {}}; endtask initial t();",
        "int y = u.f({1'b1, {}});",
        "int y = u.f({u.x, {}}) + 1;",
    ] {
        let source = format!(
            "module leaf; logic [7:0] x;\n  \
             function automatic int f(input int a); return a; endfunction\n\
             endmodule\nmodule top; leaf u();\n  {body}\nendmodule\n"
        );
        for (text, valid) in [(source.replace("{}", "1'b0"), true), (source, false)] {
            let errors = errors_without_notes(&text, language).unwrap();
            if valid {
                assert!(errors.is_empty(), "{text}: {errors:?}");
            } else {
                let [(at, message)] = errors.as_slice() else {
                    panic!("{text}: {errors:?}");
                };
                assert_eq!(*at, place(&text, "{}"));
                assert!(
                    message.starts_with("`{}` is an empty unpacked array"),
                    "{message}"
                );
            }
            fs::write(&path, &text).unwrap();
            for (simulator, _, version) in &references {
                let (accepted, printed) = read_by(simulator, language, &path);
                assert_eq!(accepted, valid, "{simulator} {version}: {text}\n{printed}");
            }
        }
    }
}
