//! An unpacked array as a terminal of a gate or of a user-defined primitive
//! (IEEE 1364-2005 clause 7, clause 8; IEEE 1800 §28.3.6, clause 29): both
//! references refuse a whole array at a one-bit terminal, in a single
//! instance and in an array, and elaboration refuses it where the terminal
//! stands. A word with a dimension left, a slice of constant bounds and a
//! whole array as an inner input Verilator reads by truncating the bits,
//! where Icarus Verilog 13.0 refuses each and elaboration follows the rule.

use super::*;

/// The user-defined primitive of the comparison: one output and one input.
const PRIMITIVE: &str = "primitive udp1(out, a);\n  output out;\n  input a;\n  table\n    0 : 0;\n    \
                         1 : 1;\n  endtable\nendprimitive\n";

/// A program of the comparison: `declarations` and `instances` in `top`.
fn program(declarations: &str, instances: &str) -> String {
    format!(
        "{PRIMITIVE}module top;\n  wire o;\n  wire [1:0] c;\n{declarations}  {instances}\n\
         endmodule\n"
    )
}

/// A whole unpacked array at a one-bit terminal of a gate or of a primitive,
/// in a single instance and in an array, on an input and on an output: both
/// references refuse each program in Verilog-2005 and in SystemVerilog, and
/// elaboration reports the terminal once with the code `connection` and
/// leaves it unconnected.
#[test]
fn an_unpacked_array_as_a_terminal_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "unpacked-terminal-refused");
    let words = "  wire [3:0] words [1:0];\n";
    // The program, where the terminal stands, what elaboration reports of
    // it, and what each reference refuses it with: Icarus Verilog under
    // `-g2005` and under `-g2012`, and Verilator.
    let cases: [(&str, String, &str, String, &str, &str, &str); 6] = [
        (
            "a whole array as the input of a single gate",
            program(words, "buf s(o, words);"),
            "words);",
            no_dimension("gate", "buf", "words", "[1:0]"),
            "Array words needs an array index here",
            "Array words needs an array index here",
            "Illegal assignment: types are not assignment compatible",
        ),
        (
            "a whole array as the output of a single gate",
            program(
                "  wire a = 1;\n  wire [3:0] out [1:0];\n",
                "buf s(out, a);",
            ),
            "out, a);\nendmodule",
            no_dimension("gate", "buf", "out", "[1:0]"),
            "Array out needs 1 indices, but got only 0",
            "Expression width 4 does not match width 1 of logic gate array port 1",
            "Illegal assignment: types are not assignment compatible",
        ),
        (
            "a whole array as a terminal of a gate array",
            program(words, "buf s[1:0] (c, words);"),
            "words);",
            no_dimension("gate", "buf", "words", "[1:0]"),
            "Array words needs an array index here",
            "Array words needs an array index here",
            "Gate primitive connection expects 2 bits or 1 bit on the gate port, but the \
             connection generates 4 bits",
        ),
        (
            "a whole array of registers as the input of a single gate",
            program("  reg [31:0] st [0:1];\n", "buf s(o, st);"),
            "st);",
            no_dimension("gate", "buf", "st", "[0:1]"),
            "Array st needs an array index here",
            "Array st needs an array index here",
            "Illegal assignment: types are not assignment compatible",
        ),
        (
            "a whole array of events as the input of a single gate",
            program("  event ev [0:1];\n", "buf s(o, ev);"),
            "ev);",
            no_dimension("gate", "buf", "ev", "[0:1]"),
            "sorry: event arrays are not supported",
            "sorry: event arrays are not supported",
            "Illegal assignment: types are not assignment compatible",
        ),
        (
            "a whole array as the input terminal of a single primitive",
            program(words, "udp1 u(o, words);"),
            "words);",
            no_dimension("primitive", "udp1", "words", "[1:0]"),
            "Array words needs an array index here",
            "Array words needs an array index here",
            "mismatch between port which is not an array, and expression which is an array",
        ),
    ];
    for (index, (name, program, needle, reported, icarus_2005, icarus_2012, verilator)) in
        cases.iter().enumerate()
    {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let found = errors_without_notes(program, language)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                found,
                [(place(program, needle), reported.clone())],
                "{name}, {language:?}"
            );
            let source = work.path().join(format!("case{index}.v"));
            fs::write(&source, program).expect("the source");
            for (simulator, _, version) in &references {
                let refused = if *simulator == "iverilog" {
                    match language {
                        Language::Verilog2005 => icarus_2005,
                        Language::SystemVerilog => icarus_2012,
                    }
                } else {
                    verilator
                };
                let (accepted, printed) = read_by(simulator, language, &source);
                assert!(
                    !accepted && printed.contains(refused),
                    "{simulator} {version}, {language:?}: reads {name} otherwise than \
                     docs/elaboration-coverage.md records; make the record again: {printed}"
                );
            }
        }
    }
}

/// The forms the references read apart, each refused by elaboration with the
/// words of the whole array: a word with a dimension left, a slice of
/// constant bounds and a whole array as an inner input of a gate, which
/// Icarus Verilog 13.0 refuses and Verilator reads, with a warning that it
/// cuts the bits of the array to the terminal; and a whole array as a
/// terminal of an array of primitives, which Verilator refuses and Icarus
/// Verilog 13.0 does not read, as it reads no array of primitives.
#[test]
fn a_word_a_slice_and_an_inner_input_of_an_array_follow_the_recorded_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "unpacked-terminal-apart");
    let cases: [(&str, String, &str, String, &str, bool, &str); 4] = [
        (
            "a word with a dimension left as the input of a single gate",
            program(
                "  wire [1:0] m [1:0][1:0];\n",
                "buf s(o, m[1]);",
            ),
            "m[1]);",
            no_dimension("gate", "buf", "m[1]", "[1:0]"),
            "needs 2 indices, but got only 1",
            true,
            "",
        ),
        (
            "a slice of constant bounds as the input of a single gate",
            program(
                "  wire [3:0] d [0:3];\n",
                "buf s(o, d[1:2]);",
            ),
            "d[1:2]);",
            no_dimension("gate", "buf", "d[1:2]", "[1:2]"),
            "Array cannot be indexed by a range",
            true,
            "",
        ),
        (
            "a whole array as an inner input of a single gate",
            program(
                "  wire [3:0] words [1:0];\n  wire r = 1;\n",
                "and s(o, words, r);",
            ),
            "words, r);",
            no_dimension("gate", "and", "words", "[1:0]"),
            "Array words needs an array index here",
            true,
            "",
        ),
        (
            "a whole array as a terminal of an array of primitives",
            program("  wire [3:0] words [1:0];\n", "udp1 u[1:0](c, words);"),
            "words);",
            no_dimension("primitive", "udp1", "words", "[1:0]"),
            "UDPs with a range (u [1:0]) are not supported",
            false,
            "Input port connection 'a' as part of a module instance array requires 1 or 2 bits, \
             but connection's VARREF 'words' generates 4 bits",
        ),
    ];
    for (index, (name, program, needle, reported, icarus, verilator_reads, verilator)) in
        cases.iter().enumerate()
    {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let found = errors_without_notes(program, language)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                found,
                [(place(program, needle), reported.clone())],
                "{name}, {language:?}"
            );
            let source = work.path().join(format!("case{index}.v"));
            fs::write(&source, program).expect("the source");
            for (simulator, _, version) in &references {
                let (accepted, printed) = read_by(simulator, language, &source);
                if *simulator == "iverilog" {
                    assert!(
                        !accepted && printed.contains(icarus),
                        "{simulator} {version}, {language:?}: reads {name} otherwise than \
                         docs/elaboration-coverage.md records; make the record again: {printed}"
                    );
                } else if *verilator_reads {
                    assert!(
                        accepted,
                        "{simulator} {version}, {language:?}: refuses {name} otherwise than \
                         docs/elaboration-coverage.md records; make the record again: {printed}"
                    );
                } else {
                    assert!(
                        !accepted && printed.contains(verilator),
                        "{simulator} {version}, {language:?}: reads {name} otherwise than \
                         docs/elaboration-coverage.md records; make the record again: {printed}"
                    );
                }
            }
        }
    }
}
