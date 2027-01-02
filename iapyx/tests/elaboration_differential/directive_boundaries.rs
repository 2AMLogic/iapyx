//! Source after a compiler directive (IEEE 1364-2005 §19, IEEE 1800 §22).

use super::*;
use iapyx::design::NetType;
use iapyx_preproc::{preprocess, Options};

const MODULE: &str = "module top; assign x = 1; endmodule";

#[derive(Clone, Copy)]
enum Outcome {
    Wire,
    Forbidden,
    Syntax,
}

use Outcome::*;

impl Outcome {
    fn matches(self, simulator: &str, ok: bool, stderr: &str) -> bool {
        match self {
            Wire => ok,
            Syntax => !ok && stderr.contains("syntax error"),
            Forbidden if simulator == "iverilog" => !ok && stderr.contains("Net x"),
            Forbidden => !ok && stderr.contains("implicit disabled"),
        }
    }
}

/// The same file compiled by the references must preprocess cleanly here
/// even when the following token is a syntax error.
fn check_iapyx(path: &PathBuf, source: &str, expected: Outcome) {
    fs::write(path, source).unwrap();
    let out = preprocess(std::slice::from_ref(path), &Options::default());
    assert!(
        out.diagnostics.is_empty(),
        "{source}\n{:?}",
        out.diagnostics
    );
    let parsed = Language::SystemVerilog.parse(&out.text);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
    let (code, what) = match expected {
        Wire => {
            assert!(found.diagnostics.is_empty(), "{source}\n{}", found.render());
            let Some(Found::Object(x)) = found.design.find("top.x") else {
                panic!("missing top.x in {source}");
            };
            let x = found.design.object(x);
            assert_eq!(
                (&x.kind, x.implicit),
                (&ObjKind::Net(NetType::Wire), true),
                "{source}"
            );
            return;
        }
        Forbidden => (
            Code::Undeclared,
            "`default_nettype none` forbids an implicit net",
        ),
        Syntax => (Code::Syntax, "`bogus`"),
    };
    let [error] = found.diagnostics.as_slice() else {
        panic!("{source}\n{}", found.render());
    };
    assert_eq!(
        (error.severity, error.code),
        (Severity::Error, code),
        "{source}"
    );
    assert!(error.message.contains(what), "{source}\n{}", found.render());
}

#[test]
fn the_next_token_means_the_same_on_either_line() {
    let work = Scratch::new("iapyx-elab", "directive-boundaries");
    let path = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let refs = references();
    let check = |source: &str, expected: Outcome| {
        check_iapyx(&path, source, expected);
        for (simulator, _, version) in &refs {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (ok, stderr) = reference_stderr(simulator, &flags, &path, &model);
            assert!(
                expected.matches(simulator, ok, &stderr),
                "{simulator} {version}\n{source}\n{stderr}"
            );
        }
    };
    for (first, close) in [
        ("`default_nettype wire", ""),
        ("`resetall", ""),
        ("`celldefine", "\n`endcelldefine"),
        ("`celldefine\n`endcelldefine", ""),
        ("`unconnected_drive pull1", "\n`nounconnected_drive"),
        ("`unconnected_drive pull1\n`nounconnected_drive", ""),
        ("`begin_keywords \"1800-2012\"", "\n`end_keywords"),
        ("`begin_keywords \"1800-2012\"\n`end_keywords", ""),
    ] {
        for gap in [" ", "\n"] {
            let start = format!("{first}{gap}");
            check(&format!("{start}{MODULE}{close}\n"), Wire);
            check(
                &format!("`define EMPTY\n{start}`EMPTY\n{MODULE}{close}\n"),
                Wire,
            );
            check(&format!("`define M {MODULE}\n{start}`M{close}\n"), Wire);
            check(&format!("{start}`define M {MODULE}\n`M{close}\n"), Wire);
            check(
                &format!("{start}`ifdef MISSING\nbogus\n`endif\n{MODULE}{close}\n"),
                Wire,
            );
            check(
                &format!("{start}`default_nettype none\n{MODULE}{close}\n"),
                Forbidden,
            );
            check(&format!("{start}bogus\n{MODULE}{close}\n"), Syntax);
        }
    }
    for first in [
        "`default_nettype wire ;",
        "`default_nettype none\nmodule a; endmodule\n`default_nettype wire ;",
        "`default_nettype none\nmodule a; endmodule : a\n`default_nettype wire ;",
        concat!(
            "`default_nettype none\nprimitive inv(output o, input i);\n",
            "table 0 : 1; 1 : 0; endtable endprimitive : inv\n`default_nettype wire ;",
        ),
        "`resetall ;",
        "`default_nettype none `resetall",
    ] {
        check(&format!("{first}\n{MODULE}\n"), Wire);
    }
}

#[test]
fn timescale_and_legacy_directives_leave_the_next_token_visible() {
    let work = Scratch::new("iapyx-elab", "legacy-directives");
    let path = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let refs = references();
    for first in [
        "`timescale 1ns/1ps",
        "`default_decay_time 50",
        "`default_decay_time infinite",
        "`default_trireg_strength 36",
        "`delay_mode_path",
        "`delay_mode_unit",
        "`delay_mode_zero",
        "`delay_mode_distributed",
    ] {
        for (next, expected) in [("", Wire), ("`default_nettype none\n", Forbidden)] {
            let source = format!("{first} {next}{MODULE}\n");
            check_iapyx(&path, &source, expected);
            for (simulator, _, version) in &refs {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (ok, stderr) = reference_stderr(simulator, &flags, &path, &model);
                let icarus = *simulator == "iverilog";
                let matches = match first {
                    "`timescale 1ns/1ps" if !icarus => {
                        !ok && stderr.contains("timeprecision syntax error")
                    }
                    "`default_trireg_strength 36" if !icarus => {
                        !ok && stderr.contains("Unsupported")
                    }
                    "`timescale 1ns/1ps" => expected.matches(simulator, ok, &stderr),
                    name if !icarus && name.starts_with("`delay_mode_") => {
                        expected.matches(simulator, ok, &stderr)
                    }
                    // A lost restriction permits x. A lost module leaves no top.
                    _ if next.is_empty() && icarus => {
                        !ok && stderr.contains("Unable to find the root module")
                    }
                    _ if next.is_empty() => !ok && stderr.contains("was not found in design"),
                    _ => ok,
                };
                assert!(matches, "{simulator} {version}\n{source}\n{stderr}");
            }
        }
    }
}
