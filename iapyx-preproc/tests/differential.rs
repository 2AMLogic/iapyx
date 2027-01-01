//! Differential test of the preprocessor against Icarus Verilog and Verilator.
//!
//! A set of programs is preprocessed three ways: by this crate, by
//! `iverilog -E` and by `verilator -E`. The three outputs are cut into
//! tokens, without whitespace and comments, and the token sequences must be
//! the same. The programs are ones both references accept, so every
//! difference is a defect here; the places where the references disagree
//! with each other or with the standard are recorded in the README.
//!
//! A second set, programs both references refuse to compile, must each make
//! this crate report an error.
//!
//! Either simulator that is not on `PATH` is reported and skipped. The
//! `pinned-oracles` CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a
//! missing simulator fail the test there, and the version each simulator
//! reports must equal the one `tools/oracle/pins.toml` pins.

use std::fs;
use std::path::Path;
use std::process::Command;

use iapyx_preproc::{preprocess, Options};

#[path = "../../tools/oracle/pin.rs"]
mod oracle_pin;

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

use oracle_pin::references;
use oracle_scratch::Scratch;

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
    concat!("`timescale 1ns/1ps /* a\n", "b */ module m; endmodule\n",),
    concat!(
        "`include \"inc.vh\" /* a\n",
        "b */ module m; wire w = `INC; endmodule\n",
    ),
    concat!(
        "`define FOO\n",
        "`ifdef FOO /* a\n",
        "b */ wire y;\n",
        "`endif\n",
        "module m; endmodule\n",
    ),
    concat!(
        "`define FOO 1\n",
        "`ifdef NOPE\n",
        "`elsif FOO /* a\n",
        "b */\n",
        "wire y;\n",
        "`endif\n",
        "module m; endmodule\n",
    ),
    concat!("`celldefine /* a\n", "b */ module m; endmodule\n",),
    concat!(
        "`define M(/* a\n",
        "b */ x) x\n",
        "module m; wire w = `M(3); endmodule\n",
    ),
    concat!(
        "`define M 1 /* a\n",
        "b */ 2\n",
        "module m; wire w = `M; endmodule\n",
    ),
    concat!(
        "`resetall\n",
        "module m;\n",
        "// one interface per port\n",
        "endmodule\n",
        "`resetall\n",
    ),
    concat!(
        "`resetall\n",
        "module m;\n",
        "initial $display(\"the interface is up\");\n",
        "endmodule\n",
        "`resetall\n",
    ),
    concat!("module m; wire \\module ; endmodule\n", "`resetall\n"),
    concat!("module m; wire \\x.module ; endmodule\n", "`resetall\n"),
    concat!("module m; wire \\a//b ; endmodule\n", "`resetall\n"),
    concat!("module m; wire \\a\"module ; endmodule\n", "`resetall\n"),
    concat!(
        "`define FOO module\n",
        "module m; wire \\a`FOO ; endmodule\n",
        "`resetall\n",
    ),
    concat!(
        "`define B\n",
        "module m;\n",
        "`ifdef A wire x; `elsif B wire y; `endif\n",
        "endmodule\n",
    ),
    concat!(
        "`define B\n",
        "module m;\n",
        "parameter P = 3\n",
        "`ifdef A\n",
        "+ 1\n",
        "`elsif B - 1\n",
        "`endif\n",
        ";\n",
        "endmodule\n",
    ),
    // The line break after the branch must not join it to the token
    // before the group.
    concat!(
        "`define B\n",
        "module m;\n",
        "wire`ifdef A x; `elsif B y;\n",
        "`endif\n",
        "endmodule\n",
    ),
    // An include of a path that is not a regular file: `/dev/null`, a
    // character device, is the empty file to both references.
    #[cfg(unix)]
    concat!(
        "`include \"/dev/null\"\n",
        "module m; wire w = 1; endmodule\n",
    ),
];

/// Programs with a block comment that never closes, on a directive's line
/// or in conditional text that is skipped. Both references reject each one
/// when they compile it, so this crate reports where the comment starts.
const REJECTED: &[&str] = &[
    concat!("`timescale 1ns/1ps /* note\n", "module m; endmodule\n",),
    concat!("`default_nettype none /* note\n", "module m; endmodule\n",),
    concat!("`celldefine /* note\n", "module m; endmodule\n",),
    concat!("`include \"inc.vh\" /* note\n", "module m; endmodule\n",),
    concat!(
        "`ifdef NOPE\n",
        "/* never closed\n",
        "`endif\n",
        "module m; endmodule\n",
    ),
];

/// A module can open on a directive's line. An escaped identifier that
/// spells its closing keyword leaves it open. Both references reject
/// `resetall inside the module when they compile it.
const REJECTED_INSIDE: &[&str] = &[
    "`default_nettype wire module m;\n`resetall\nendmodule\n",
    concat!(
        "module m; wire \\endmodule ;\n",
        "`resetall\n",
        "endmodule\n"
    ),
    concat!(
        "`define FOO endmodule\n",
        "module m; wire \\`FOO ;\n",
        "`resetall\n",
        "endmodule\n",
    ),
];

/// The file the programs that `include one name.
const INCLUDED: &str = "`define INC 7\n";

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
    (
        28,
        "verilator",
        "Verilator keeps a macro use inside an escaped identifier as written; Icarus Verilog
         and iapyx expand it there",
    ),
    (
        21,
        "iverilog",
        "A block comment that runs over several lines inside a `define (IEEE 1364-2005
         §19.3.1): Icarus Verilog ends the macro text at the comment's first line, Verilator
         and iapyx replace the whole comment with one space",
    ),
];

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
        "iverilog" => command
            .args(["-g2012", "-o"])
            .arg(&file)
            .arg("-I")
            .arg(work),
        _ => command
            .args(["--default-language", "1800-2017", "-Wno-fatal"])
            .arg(format!("+incdir+{}", work.display())),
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

/// Compiles the program with a reference, as a user would, and says so when
/// the reference accepts it.
fn compile(name: &str, simulator: &Path, source: &Path, work: &Path) -> Result<(), String> {
    let mut command = Command::new(simulator);
    match name {
        "iverilog" => command
            .args(["-g2012", "-s", "m", "-o"])
            .arg(work.join("rejected.vvp"))
            .arg("-I")
            .arg(work),
        _ => command
            .args([
                "--lint-only",
                "--default-language",
                "1800-2017",
                "-Wno-fatal",
                "--top-module",
                "m",
            ])
            .arg(format!("+incdir+{}", work.display())),
    };
    let output = command
        .arg(source)
        .output()
        .map_err(|error| format!("{}: {error}", simulator.display()))?;
    if output.status.success() {
        return Err(format!("{} accepted the program", simulator.display()));
    }
    Ok(())
}

fn first_difference(ours: &[String], theirs: &[String]) -> Option<String> {
    for (index, (a, b)) in ours.iter().zip(theirs).enumerate() {
        if a != b {
            return Some(format!("token {index}: iapyx {a:?}, reference {b:?}"));
        }
    }
    (ours.len() != theirs.len()).then(|| format!("{} tokens against {}", ours.len(), theirs.len()))
}

fn scratch_directory(tag: &str) -> Scratch {
    let work = Scratch::new("iapyx-preproc", tag);
    fs::write(work.path().join("inc.vh"), INCLUDED).expect("the included file");
    work
}

#[test]
fn the_references_and_iapyx_preprocess_the_same_program_to_the_same_tokens() {
    let references = references();
    let work = scratch_directory("differential");
    let mut failures = Vec::new();
    for (index, program) in PROGRAMS.iter().enumerate() {
        let source = work.path().join(format!("case{index}.v"));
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
            match run(name, path, &source, work.path()) {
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
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Both references must refuse to compile each program, and this crate must
/// report an error that names `message`.
fn the_references_reject(programs: &[&str], tag: &str, message: &str) {
    let references = references();
    let work = scratch_directory(tag);
    let mut failures = Vec::new();
    for (index, program) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, program).expect("the source");
        let ours = preprocess(std::slice::from_ref(&source), &Options::default());
        assert!(
            ours.diagnostics
                .iter()
                .any(|diagnostic| diagnostic.is_error() && diagnostic.message.contains(message)),
            "rejected case {index}: {:?}",
            ours.diagnostics
        );
        for (name, path, _) in &references {
            if let Err(error) = compile(name, path, &source, work.path()) {
                failures.push(format!("rejected case {index} against {name}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_references_reject_a_block_comment_that_never_closes() {
    the_references_reject(
        REJECTED,
        "rejected",
        "a block comment that starts here is never closed",
    );
}

#[test]
fn the_references_reject_a_resetall_inside_a_design_element() {
    the_references_reject(
        REJECTED_INSIDE,
        "rejected-inside",
        "`resetall` is not allowed inside a design element",
    );
}
