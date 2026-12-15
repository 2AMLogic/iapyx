//! Differential test of the preprocessor against Icarus Verilog and Verilator.
//!
//! A set of programs is preprocessed three ways: by this crate, by
//! `iverilog -E` and by `verilator -E`. The three outputs are cut into
//! tokens, without whitespace and comments, and the token sequences must be
//! the same. The programs are ones both references accept, so every
//! difference is a defect here; the places where the references disagree
//! with each other or with the standard are recorded in the README.
//!
//! Either simulator that is not on `PATH` is reported and skipped. The
//! `pinned-oracles` CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a
//! missing simulator fail the test there, and the version each simulator
//! reports must equal the one `tools/oracle/pins.toml` pins.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use iapyx_preproc::{preprocess, Options};

const PROGRAMS: &[&str] = &[
    concat!(
        "`define W 8\n",
        "`define MAX(a,b) ((a) > (b)) ? (a) : (b)\n",
        "`define S \"hi\"\n",
        "`define T(x) `\"x: `\\`\"y`\\`\"`\"\n",
        "`define CAT(a,b) a``b\n",
        "`define SELF SELF\n",
        "`define N(x) x\n",
        "module m; // trailing\n",
        "  wire [`W-1:0] x; /* inline */\n",
        "  initial begin\n",
        "    $display(`S, `T(left), `CAT(clk,master), `SELF, `N(`N(7)));\n",
        "    x = `MAX(1,\n",
        "      2);\n",
        "  end\n",
        "endmodule\n",
    ),
    concat!(
        "`define D(x,y) initial $display(\"start\", x , y, \"end\");\n",
        "module top ();\n",
        "`D( \"msg1\" , \"msg2\" )\n",
        "`D( \" msg1\", )\n",
        "`D(, \"msg2 \")\n",
        "`D(,)\n",
        "endmodule\n",
    ),
    concat!(
        "`define MACRO1(a=5,b=\"B\",c) initial $display(a,,b,,c);\n",
        "`define MACRO3(a=5, b=0, c=\"C\") initial $display(a,,b,,c);\n",
        "module top ();\n",
        "`MACRO1 ( , 2, 3 )\n",
        "`MACRO3 ( 1 )\n",
        "`MACRO3 ( )\n",
        "endmodule\n",
    ),
    concat!(
        "`define HI Hello\n",
        "`define LO \"`HI, world\"\n",
        "`define H(x) \"Hello, x\"\n",
        "module top ();\n",
        "initial begin\n",
        "\t$display(\"`HI, world\");\n",
        "\t$display(`LO);\n",
        "\t$display(`H(world));\n",
        "end\n",
        "endmodule\n",
    ),
    concat!(
        "`define wordsize 8\n",
        "`define var_nand(dly) nand #dly\n",
        "module top ();\n",
        "logic [1:`wordsize] data;\n",
        "`var_nand(2) g121 (q21, n10, n11);\n",
        "endmodule\n",
    ),
    concat!(
        "`define A 1 // comment\n",
        "`define B 2 /* block */ 3\n",
        "`define C(x) x /* c */ y\n",
        "`define E \\\n",
        "  continued \\\n",
        "  text\n",
        "module top; initial $display(`A, `B, `C(a), `E); endmodule\n",
    ),
    concat!(
        "`define ONE 1\n",
        "`define STR(x) `\"x`\"\n",
        "`define CAT(a,b) a``b\n",
        "module top;\n",
        "initial begin\n",
        "  $display(`CAT(`ONE,2));\n",
        "  $display(`STR(a\n",
        "  b));\n",
        "  $display(`STR(`ONE));\n",
        "end\n",
        "endmodule\n",
    ),
    concat!(
        "`define DO_IT `define INNER 42\n",
        "module top;\n",
        "`DO_IT\n",
        "initial $display(`INNER);\n",
        "endmodule\n",
    ),
    concat!(
        "`define behavioral\n",
        "module and_op (a, b, c);\n",
        "\toutput a;\n",
        "\tinput b, c;\n",
        "\t`ifdef behavioral\n",
        "\t\twire a = b & c;\n",
        "\t`else\n",
        "\t\tand a1 (a,b,c);\n",
        "\t`endif\n",
        "wire p `ifdef behavioral , q `endif ;\n",
        "endmodule\n",
    ),
    concat!(
        "`define wow\n",
        "`define nest_one\n",
        "module test(out);\n",
        "output out;\n",
        "`ifdef wow\n",
        "\tinitial $display(\"wow is defined\");\n",
        "\t`ifdef nest_one\n",
        "\t\tinitial $display(\"nest_one is defined\");\n",
        "\t\t`ifdef nest_two\n",
        "\t\t\tinitial $display(\"nest_two is defined\");\n",
        "\t\t`else\n",
        "/* a comment with `ifdef and `endif inside */\n",
        "\t\t\tinitial $display(\"nest_two is not defined\");\n",
        "\t\t`endif\n",
        "\t`endif\n",
        "`else\n",
        "\tinitial $display(\"wow is not defined\");\n",
        "`endif\n",
        "endmodule\n",
    ),
    concat!(
        "`ifdef first_block\n",
        "`elsif second_block\n",
        "wire a;\n",
        "`else\n",
        "`ifndef last_result\n",
        "wire b;\n",
        "`elsif real_last\n",
        "wire c;\n",
        "`endif\n",
        "`endif\n",
        "module test; endmodule\n",
    ),
    concat!(
        "`timescale 1 ns / 1 ps\n",
        "`default_nettype wire\n",
        "`celldefine\n",
        "`unconnected_drive pull1\n",
        "`nounconnected_drive\n",
        "`pragma foo something, somethingelse = 7, \"abcdef\"\n",
        "`resetall\n",
        "`timescale 10 us / 100 ns\n",
        "module top ();\n",
        "`line 1 \"somefile\" 2\n",
        "initial $display(`__LINE__);\n",
        "endmodule\n",
    ),
    concat!(
        "`undef NOTHING\n",
        "`define FOO \"foo\"\n",
        "`undef FOO\n",
        "`ifdef FOO\n",
        "wire old;\n",
        "`endif\n",
        "`undefineall\n",
        "`define FOO(x,y) (x + y)\n",
        "module m; assign w = `FOO(1,2); endmodule\n",
    ),
    concat!(
        "`define FOO bar\n",
        "module top; wire \\x`FOO y; endmodule\n",
    ),
    concat!(
        "`define M(a) \\a[0] = 1;\n",
        "module top; wire z; initial `M(z); endmodule\n",
    ),
];

/// The cases a reference decides its own way, with why. Each is recorded in
/// the README under the differential record.
const DISAGREEMENTS: &[(usize, &str, &str)] = &[
    (
        3,
        "iverilog",
        "Icarus Verilog substitutes a formal argument inside a string literal; the macro string
         is the standard's way to allow that, and Verilator and iapyx leave the literal as
         written",
    ),
    (
        13,
        "verilator",
        "Verilator keeps a macro use inside an escaped identifier as written; Icarus Verilog
         and iapyx expand it there",
    ),
];

fn simulator(name: &str) -> Option<(PathBuf, String)> {
    let flag = if name == "iverilog" {
        "-V"
    } else {
        "--version"
    };
    let output = Command::new(name).arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    Some((PathBuf::from(name), version))
}

/// The version `tools/oracle/pins.toml` pins for a simulator: the quoted
/// `version` of its section, read as `tools/oracle/oracle` reads the file.
fn pinned_version(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/oracle/pins.toml");
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let mut section = "";
    for line in text.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            section = header.trim_end_matches(']');
        } else if section == name {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "version" {
                    let value = value.trim();
                    return value
                        .strip_prefix('"')
                        .and_then(|quoted| quoted.split('"').next())
                        .unwrap_or(value)
                        .to_owned();
                }
            }
        }
    }
    panic!("{path} pins no version for {name}")
}

/// With `IAPYX_REQUIRE_ORACLES` set, fail unless the simulator on `PATH`
/// reports the version `pins.toml` pins: the same token `tools/oracle/oracle`
/// compares, so a required run never measures another build. Without the
/// variable any version runs and its banner is only printed.
fn require_pin(name: &str) {
    if env::var_os("IAPYX_REQUIRE_ORACLES").is_none() {
        return;
    }
    let flag = if name == "iverilog" {
        "-V"
    } else {
        "--version"
    };
    let label = if name == "iverilog" {
        "Icarus Verilog version "
    } else {
        "Verilator "
    };
    let stdout = Command::new(name)
        .arg(flag)
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    let Some(reported) = stdout
        .find(label)
        .and_then(|at| stdout[at + label.len()..].split_whitespace().next())
    else {
        panic!("{name} {flag} prints no version banner: {stdout:?}")
    };
    let pinned = pinned_version(name);
    assert_eq!(
        reported, pinned,
        "{name} on PATH reports {reported}; tools/oracle/pins.toml pins {pinned}. \
         Put the pinned wrappers first on PATH (tools/oracle/README.md)"
    );
}

/// The tokens of preprocessed text: names, numbers, strings, compiler
/// directives, and every other character on its own. Comments, and the
/// `` `line `` markers Verilator writes, are not tokens.
fn tokens(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let byte = bytes[pos];
        if byte.is_ascii_whitespace() {
            pos += 1;
        } else if text[pos..].starts_with("//") {
            pos += text[pos..].find('\n').unwrap_or(text.len() - pos);
        } else if text[pos..].starts_with("/*") {
            pos += text[pos + 2..]
                .find("*/")
                .map_or(text.len() - pos, |at| at + 4);
        } else if byte == b'`' && text[pos..].starts_with("`line") {
            pos += text[pos..].find('\n').unwrap_or(text.len() - pos);
        } else if byte == b'"' {
            let (length, _) = iapyx_preproc::scan::string_len(&text[pos..]);
            let literal = &text[pos..pos + length];
            let runs: Vec<&str> = literal.split_whitespace().collect();
            tokens.push(if runs.len() <= 1 {
                literal.to_owned()
            } else {
                runs.join(" ")
            });
            pos += length;
        } else if byte == b'`' || iapyx_preproc::scan::is_ident_start(byte) {
            let start = pos;
            pos += usize::from(byte == b'`');
            while pos < bytes.len() && iapyx_preproc::scan::is_ident_char(bytes[pos]) {
                pos += 1;
            }
            tokens.push(text[start..pos].to_owned());
        } else {
            tokens.push((byte as char).to_string());
            pos += 1;
        }
    }
    tokens
}

fn run(name: &str, simulator: &Path, source: &Path, work: &Path) -> Result<String, String> {
    let mut command = Command::new(simulator);
    command.arg("-E");
    let file = work.join("pp.v");
    match name {
        "iverilog" => command.args(["-g2012", "-o"]).arg(&file),
        _ => command.args(["--default-language", "1800-2017", "-Wno-fatal"]),
    };
    let output = command
        .arg(source)
        .output()
        .map_err(|error| format!("{}: {error}", simulator.display()))?;
    if !output.status.success() {
        return Err(format!(
            "{} rejected the program: {}",
            simulator.display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    if name == "iverilog" {
        fs::read_to_string(&file).map_err(|error| error.to_string())
    } else {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn first_difference(ours: &[String], theirs: &[String]) -> Option<String> {
    for (index, (a, b)) in ours.iter().zip(theirs).enumerate() {
        if a != b {
            return Some(format!("token {index}: iapyx {a:?}, reference {b:?}"));
        }
    }
    (ours.len() != theirs.len()).then(|| format!("{} tokens against {}", ours.len(), theirs.len()))
}

#[test]
fn the_references_and_iapyx_preprocess_the_same_program_to_the_same_tokens() {
    let required = env::var_os("IAPYX_REQUIRE_ORACLES").is_some();
    let references: Vec<(&str, PathBuf, String)> = ["iverilog", "verilator"]
        .into_iter()
        .filter_map(|name| match simulator(name) {
            Some((path, version)) => {
                require_pin(name);
                Some((name, path, version))
            }
            None => {
                assert!(
                    !required,
                    "{name} is not installed; the pinned wrappers should be on PATH"
                );
                eprintln!("SKIP {name}: not installed");
                None
            }
        })
        .collect();
    let work = env::temp_dir().join(format!("iapyx-preproc-differential-{}", std::process::id()));
    fs::create_dir_all(&work).expect("a scratch directory");
    let mut failures = Vec::new();
    for (index, program) in PROGRAMS.iter().enumerate() {
        let source = work.join(format!("case{index}.v"));
        fs::write(&source, program).expect("the source");
        let ours = preprocess(std::slice::from_ref(&source), &Options::default());
        assert!(!ours.has_errors(), "case {index}: {:?}", ours.diagnostics);
        assert!(ours.map.check().is_ok(), "case {index}");
        let ours = tokens(&ours.text);
        for (name, path, version) in &references {
            if let Some((_, _, why)) = DISAGREEMENTS
                .iter()
                .find(|(case, reference, _)| *case == index && reference == name)
            {
                eprintln!("case {index} against {name}: recorded disagreement: {why}");
                continue;
            }
            match run(name, path, &source, &work) {
                Ok(text) => {
                    if let Some(difference) = first_difference(&ours, &tokens(&text)) {
                        failures.push(format!("case {index} against {name}: {difference}"));
                    }
                }
                Err(error) => failures.push(format!("case {index} against {name}: {error}")),
            }
            eprintln!(
                "case {index} against {name} {version}: {} tokens",
                ours.len()
            );
        }
    }
    fs::remove_dir_all(&work).ok();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
