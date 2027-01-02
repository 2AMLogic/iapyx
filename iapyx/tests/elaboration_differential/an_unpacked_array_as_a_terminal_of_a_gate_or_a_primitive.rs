//! Unpacked arrays at gate and primitive terminals (IEEE 1364-2005
//! clauses 7 and 8, IEEE 1800 §28.3.6 and clause 29). The pinned references
//! disagree on gate connections with one-bit elements and on an array
//! connected to an array of user-defined primitives.

use super::*;

/// The user-defined primitive of the comparison: one output and one input.
const PRIMITIVE: &str =
    "primitive udp1(out, a);\n  output out;\n  input a;\n  table\n    0 : 0;\n    \
                         1 : 1;\n  endtable\nendprimitive\n";

/// A program of the comparison: `declarations` and `instances` in `top`.
fn program(declarations: &str, instances: &str) -> String {
    format!(
        "{PRIMITIVE}module top;\n  wire o;\n  wire [1:0] c;\n{declarations}  {instances}\n\
         endmodule\n"
    )
}

/// Both references refuse these terminals in Verilog-2005 and in
/// SystemVerilog. Elaboration reports each once, at the connection.
#[test]
fn an_unpacked_array_as_a_terminal_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "unpacked-terminal-refused");
    let words = "  wire [3:0] words [1:0];\n";
    let slice = "  wire [3:0] d [0:3];\n  localparam L = 2;\n";
    let hierarchical = |instances| {
        format!(
            "module sub; wire [3:0] words [1:0]; endmodule\n{}",
            program("  sub su();\n", instances)
        )
    };
    // The program, where the terminal stands, what elaboration reports of
    // it, and what each reference refuses it with: Icarus Verilog under
    // `-g2005` and under `-g2012`, and Verilator.
    let cases = [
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
            program("  wire a = 1;\n  wire [3:0] out [1:0];\n", "buf s(out, a);"),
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
        (
            "a word with a dimension left as the input of a single gate",
            program("  wire [1:0] m [1:0][1:0];\n", "buf s(o, m[1]);"),
            "m[1]);",
            no_dimension("gate", "buf", "m[1]", "[1:0]"),
            "needs 2 indices, but got only 1",
            "needs 2 indices, but got only 1",
            "unpacked aggregate and integral type",
        ),
        (
            "a slice of constant bounds as the input of a single gate",
            program("  wire [3:0] d [0:3];\n", "buf s(o, d[1:2]);"),
            "d[1:2]);",
            no_dimension("gate", "buf", "d[1:2]", "[1:2]"),
            "Array cannot be indexed by a range",
            "Array cannot be indexed by a range",
            "unpacked aggregate and integral type",
        ),
        (
            "a slice with a parameter bound at a gate",
            program(slice, "buf s(o, d[1:L]);"),
            "d[1:L]);",
            no_dimension("gate", "buf", "d[1:L]", "[1:2]"),
            "Array cannot be indexed by a range",
            "Array cannot be indexed by a range",
            "unpacked aggregate and integral type",
        ),
        (
            "a slice with a parameter bound at a primitive",
            program(slice, "udp1 u(o, d[1:L]);"),
            "d[1:L]);",
            no_dimension("primitive", "udp1", "d[1:L]", "[1:2]"),
            "Array cannot be indexed by a range",
            "Array cannot be indexed by a range",
            "mismatch between port which is not an array, and expression which is an array",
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
            "Array words needs an array index here",
            "Operator AND expects a numeric LHS operand",
        ),
        (
            "a hierarchical array as a gate input",
            hierarchical("buf s(o, su.words);"),
            "su.words);",
            no_dimension("gate", "buf", "su.words", "[1:0]"),
            "Array su.words needs an array index here",
            "Array su.words needs an array index here",
            "Illegal assignment: types are not assignment compatible",
        ),
        (
            "a hierarchical array as a gate output",
            hierarchical("buf s(su.words, o);"),
            "su.words, o);",
            no_dimension("gate", "buf", "su.words", "[1:0]"),
            "Array su.words needs 1 indices, but got only 0",
            "Expression width 4 does not match width 1 of logic gate array port 1",
            "Illegal assignment: types are not assignment compatible",
        ),
        (
            "a hierarchical array as a primitive input",
            hierarchical("udp1 u(o, su.words);"),
            "su.words);",
            no_dimension("primitive", "udp1", "su.words", "[1:0]"),
            "Array su.words needs an array index here",
            "Array su.words needs an array index here",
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

/// A single bit per element does not turn an unpacked array into a vector.
/// Verilator's response to the input depends on whether the output is used.
/// Icarus Verilog drives just one element of the output in SystemVerilog.
#[test]
fn one_bit_elements_at_gate_terminals_follow_the_recorded_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "one-bit-array-terminal");
    let input = "wire words [1:0]; buf s[1:0](c, words); endmodule\n";
    let output = "module top; wire a = 1; wire out [1:0]; buf s(out, a);
  initial #1 $display(\"%b%b\", out[1], out[0]);
endmodule\n";
    let missing_index = "Array words needs an array index here";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let output_error = match language {
            Language::Verilog2005 => Some("Array out needs 1 indices, but got only 0"),
            Language::SystemVerilog => None,
        };
        // Each reference either refuses the source with the given text
        // or accepts it (None).
        let cases = [
            (
                format!("module top; wire [1:0] c; {input}"),
                "words);",
                "words",
                Some(missing_index),
                None,
            ),
            (
                format!("module top(output [1:0] c); {input}"),
                "words);",
                "words",
                Some(missing_index),
                Some("Non packed vertex has no 'width'"),
            ),
            (
                output.to_owned(),
                "out, a);",
                "out",
                output_error,
                Some("Illegal assignment: types are not assignment compatible"),
            ),
        ];
        for (index, (program, needle, name, icarus, verilator)) in cases.into_iter().enumerate() {
            let found = errors_without_notes(&program, language).expect("the gate terminal");
            assert_eq!(
                found,
                [(
                    place(&program, needle),
                    no_dimension("gate", "buf", name, "[1:0]")
                )],
                "{language:?}: {program}"
            );
            let source = work.path().join(format!("gate{index}.v"));
            fs::write(&source, &program).expect("the source");
            for (simulator, _, version) in &references {
                // Only the SystemVerilog output case builds a model in Icarus.
                if *simulator == "iverilog" && icarus.is_none() {
                    let result =
                        run_iverilog(&source, work.path(), index).expect("read the output");
                    assert_eq!(result.trim(), "z1");
                    continue;
                }
                let expected = if *simulator == "iverilog" {
                    icarus
                } else {
                    verilator
                };
                let (accepted, printed) = read_by(simulator, language, &source);
                assert!(
                    match expected {
                        Some(message) => !accepted && printed.contains(message),
                        None => accepted,
                    },
                    "{simulator} {version}, {language:?}: {program} differs from the record: {printed}"
                );
            }
        }
    }
}

/// Icarus Verilog 13.0 does not support primitive arrays. Verilator
/// 5.054 selects an element for each primitive and truncates its bits.
#[test]
fn an_unpacked_array_at_a_primitive_array_follows_the_recorded_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "unpacked-terminal-apart");
    let program = program("  wire [3:0] words [1:0];\n", "udp1 u[1:0](c, words);");
    let source = work.path().join("array.v");
    fs::write(&source, &program).expect("the source");
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let found = errors_without_notes(&program, language).expect("the terminal");
        assert_eq!(
            found,
            [(
                place(&program, "words);"),
                no_dimension("primitive", "udp1", "words", "[1:0]")
            )],
            "{language:?}"
        );
        for (simulator, _, version) in &references {
            let (accepted, printed) = read_by(simulator, language, &source);
            let matches_record = if *simulator == "iverilog" {
                !accepted && printed.contains("UDPs with a range (u [1:0]) are not supported")
            } else {
                accepted
                    && printed.contains("Warning-WIDTHTRUNC")
                    && printed.contains("ARRAYSEL generates 4 bits")
            };
            assert!(
                matches_record,
                "{simulator} {version}, {language:?}: primitive array differs from the record in docs/elaboration-coverage.md: {printed}"
            );
        }
    }
}
