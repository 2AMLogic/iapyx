//! A call, and a select of an array word, as the actual of an instance
//! array (IEEE 1364-2005 clause 7, §10.3, §12.1; IEEE 1800 §13.4, §23.3.3,
//! §28.3.6): Icarus Verilog 13.0 and Verilator 5.054 read each by its bits
//! as they read an operator expression, and refuse the forms elaboration
//! refuses.

use super::*;

/// The program of the comparison: a function of one bit and of two, one of
/// four, a system function, a word of an unpacked array, a word selected
/// with a variable index, a word of a two-dimensional array, a packed
/// select of a word, and each as the actual of a gate array and of an
/// array of modules, on an input and on an output.
const PROGRAM: &str = r#"module pair(input [1:0] b, output [1:0] z); assign z = ~b; endmodule
module top;
  reg a, b;
  reg [1:0] c, d, e;
  reg [3:0] s, t;
  integer i;
  wire [1:0] y1, y2, y4, y5;
  wire [3:0] y3, y6, z1, z2;
  wire [1:0] words [1:0];
  wire [3:0] wide [0:1];
  wire [1:0] m [1:0][1:0];
  wire [1:0] dwords [1:0];
  wire [1:0] w1, w3, w4;
  wire [3:0] w2, z3, z4, z5;
  function f1(input x);
    f1 = ~x;
  endfunction
  function [1:0] f(input [1:0] x);
    f = ~x;
  endfunction
  function [4:7] g(input [1:0] x);
    g = {x, x};
  endfunction
  buf g1[1:0] (y1, f(c));
  and g2[1:0] (y2, f(c), c);
  buf g3[3:0] (y3, g(d));
  buf g4[1:0] (y4, f1(a));
  buf g5[1:0] (y5, $signed(a));
  and g6[3:0] (y6, g(d), s);
  pair p[1:0] (.b(g(e)), .z(z1));
  pair w[1:0] (.b(f(c)), .z(z2));
  buf b1[1:0] (w1, words[0]);
  buf b2[3:0] (w2, wide[0]);
  buf b3[1:0] (w3, words[i]);
  buf b4[1:0] (w4, m[1][0]);
  buf d1[1:0] (dwords[0], c);
  pair x[1:0] (.b(wide[1][1:0]), .z(z3));
  pair y[1:0] (.b(words[0]), .z(z4));
  pair q[1:0] (.b(wide[1]), .z(z5));
  assign words[0] = ~c;
  assign words[1] = c ^ 2'b10;
  assign wide[0] = s;
  assign wide[1] = t;
  assign m[0][0] = 2'b00;
  assign m[0][1] = 2'b01;
  assign m[1][0] = 2'b10;
  assign m[1][1] = 2'b11;
  initial begin
    a = 1; b = 1; c = 2'b01; d = 2'b10; e = 2'b11; s = 4'b0110; t = 4'b1001;
    i = 0;
    #1 $display("y1=%b y2=%b y3=%b y4=%b y5=%b y6=%b z1=%b z2=%b", y1, y2, y3, y4, y5, y6, z1, z2);
    #1 $display("w1=%b w2=%b w3=%b w4=%b dw0=%b z3=%b z4=%b z5=%b", w1, w2, w3, w4, dwords[0], z3, z4, z5);
    a = 0; c = 2'b10; d = 2'b01; e = 2'b01; s = 4'b1011; t = 4'b0101;
    i = 1;
    #1 $display("y1=%b y2=%b y3=%b y4=%b y5=%b y6=%b z1=%b z2=%b", y1, y2, y3, y4, y5, y6, z1, z2);
    #1 $display("w1=%b w2=%b w3=%b w4=%b dw0=%b z3=%b z4=%b z5=%b", w1, w2, w3, w4, dwords[0], z3, z4, z5);
  end
endmodule
"#;

/// What both references print for [`PROGRAM`], in Verilog-2005 and in
/// SystemVerilog, sorted as [`lines`] sorts them.
const PRINTED: [&str; 4] = [
    "w1=01 w2=1011 w3=00 w4=10 dw0=10 z3=1010 z4=1010 z5=1010",
    "w1=10 w2=0110 w3=10 w4=10 dw0=01 z3=1010 z4=0101 z5=0110",
    "y1=01 y2=00 y3=0101 y4=11 y5=00 y6=0001 z1=1010 z2=1010",
    "y1=10 y2=00 y3=1010 y4=00 y5=11 y6=0010 z1=0000 z2=0101",
];

/// A call as the actual of an instance array is read by its bits, as an
/// operator expression is (IEEE 1364-2005 clause 7, §10.3, §12.1; IEEE 1800
/// §13.4, §23.3.3, §28.3.6): as wide as the port, every element takes it
/// whole, and as wide as the port times the elements, each takes its
/// share, a select of the call from its least significant bit, the element
/// of the left bound as written taking the most significant bits, so the
/// function is called once, at the width of its result. The width is the
/// self-determined one of the type the function returns, a system function
/// too. A select of a name that is no select of a single packed vector, a
/// word of an unpacked array with every dimension indexed, a packed select
/// of such a word or a word selected with a variable index, is read so
/// too, as one unsigned vector as wide as its type (IEEE 1364-2005 §5.2.1;
/// IEEE 1800 §11.5.1). Icarus Verilog 13.0 and Verilator 5.054 read each
/// form so, in Verilog-2005 and in SystemVerilog, and print the same lines
/// as each other; what they print is pinned beside the connections
/// elaboration gives each element. Measured on 2026-12-27.
#[test]
fn a_call_and_a_select_of_an_array_word_as_an_actual_of_an_instance_array_bind_as_the_references_bind_it(
) {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-calls-and-words");
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parsed = language.parse(PROGRAM);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{}", found.render());
        // A result as wide as the terminal of each gate: whole, to each
        // element.
        for (gate, call) in [("g4", "f1(a)"), ("g5", "$signed(a)")] {
            for element in [1, 0] {
                assert_eq!(
                    connections_of(&found, &format!("top.{gate}[{element}]")),
                    [format!("y{}[{element}]", &gate[1..]), call.to_owned()],
                    "{language:?}"
                );
            }
        }
        // A result as wide as the terminal times the gates: a select of
        // the call per element, from its least significant bit.
        for element in [1, 0] {
            assert_eq!(
                connections_of(&found, &format!("top.g1[{element}]")),
                [format!("y1[{element}]"), format!("f(c)[{element}]")],
                "{language:?}"
            );
            assert_eq!(
                connections_of(&found, &format!("top.g2[{element}]")),
                [
                    format!("y2[{element}]"),
                    format!("f(c)[{element}]"),
                    format!("c[{element}]")
                ],
                "{language:?}"
            );
        }
        // The leftmost bit of g is index 4, its rightmost index 7.
        for (element, index) in (0..4).zip((4..=7).rev()) {
            assert_eq!(
                connections_of(&found, &format!("top.g3[{element}]")),
                [format!("y3[{element}]"), format!("g(d)[{index}]")],
                "{language:?}"
            );
            assert_eq!(
                connections_of(&found, &format!("top.g6[{element}]")),
                [
                    format!("y6[{element}]"),
                    format!("g(d)[{index}]"),
                    format!("s[{element}]")
                ],
                "{language:?}"
            );
        }
        // A port of two bits takes the call whole when it is two bits, and
        // two bits of it for its share when it is four.
        assert_eq!(connections_of(&found, "top.w[1]"), ["f(c)", "z2[3:2]"]);
        assert_eq!(connections_of(&found, "top.w[0]"), ["f(c)", "z2[1:0]"]);
        assert_eq!(connections_of(&found, "top.p[1]"), ["g(e)[4:5]", "z1[3:2]"]);
        assert_eq!(connections_of(&found, "top.p[0]"), ["g(e)[6:7]", "z1[1:0]"]);

        // A word as wide as the terminal of each gate: a select of the word
        // per element, from its least significant bit; a word driven by an
        // array takes a bit per element; a variable index stays in the word
        // the elements select.
        for element in [1, 0] {
            assert_eq!(
                connections_of(&found, &format!("top.b1[{element}]")),
                [format!("w1[{element}]"), format!("words[0][{element}]")],
                "{language:?}"
            );
            assert_eq!(
                connections_of(&found, &format!("top.b3[{element}]")),
                [format!("w3[{element}]"), format!("words[i][{element}]")],
                "{language:?}"
            );
            assert_eq!(
                connections_of(&found, &format!("top.b4[{element}]")),
                [format!("w4[{element}]"), format!("m[1][0][{element}]")],
                "{language:?}"
            );
            assert_eq!(
                connections_of(&found, &format!("top.d1[{element}]")),
                [format!("dwords[0][{element}]"), format!("c[{element}]")],
                "{language:?}"
            );
        }
        for element in 0..4 {
            assert_eq!(
                connections_of(&found, &format!("top.b2[{element}]")),
                [format!("w2[{element}]"), format!("wide[0][{element}]")],
                "{language:?}"
            );
        }
        // A port of two bits takes the word whole when the word, or its
        // packed select, is two bits, and two bits of a four-bit word for
        // its share.
        assert_eq!(
            connections_of(&found, "top.x[1]"),
            ["wide[1][1:0]", "z3[3:2]"],
            "{language:?}"
        );
        assert_eq!(connections_of(&found, "top.y[1]"), ["words[0]", "z4[3:2]"]);
        assert_eq!(
            connections_of(&found, "top.q[1]"),
            ["wide[1][3:2]", "z5[3:2]"]
        );
        assert_eq!(
            connections_of(&found, "top.q[0]"),
            ["wide[1][1:0]", "z5[1:0]"]
        );

        let source = work.path().join("case0.v");
        fs::write(&source, PROGRAM).expect("the source");
        for (simulator, _, version) in &references {
            let printed = match *simulator {
                "iverilog" if language == Language::Verilog2005 => {
                    run_iverilog_as("-g2005", &source, work.path(), 0)
                }
                "iverilog" => run_iverilog(&source, work.path(), 0),
                _ if language == Language::Verilog2005 => {
                    run_verilator_as(Some("1364-2005"), &source, work.path(), 0)
                }
                _ => run_verilator(&source, work.path(), 0),
            }
            .unwrap_or_else(|error| panic!("{simulator} {version} reads the program: {error}"));
            assert_eq!(
                lines(&printed),
                PRINTED,
                "{simulator} {version}, {language:?}: binds a call or a select of an array word \
                 otherwise; make the record in docs/elaboration-coverage.md again: {printed}"
            );
        }
    }
}

/// A slice of a multidimensional packed value as the actual of an instance
/// array, `v[1]` of `logic [1:0][3:0] v`, is of IEEE 1800 alone (§11.5.1)
/// and is read as one unsigned vector as wide as its type, as a word of an
/// unpacked array is: Verilator 5.054 reads it so and prints what the
/// bits give; Icarus Verilog 13.0 reads it alike.
#[test]
fn a_slice_of_a_multidimensional_packed_value_as_an_actual_of_an_instance_array_is_read_as_the_references_read_it(
) {
    let program = r#"module top;
  reg [1:0][3:0] v;
  wire [3:0] w5;
  wire [1:0] w7;
  buf b5[3:0] (w5, v[1]);
  buf b6[1:0] (w7, v[1][3:2]);
  initial begin
    v = 8'b1011_0001; #1 $display("w5=%b w7=%b", w5, w7);
    v = 8'b0110_1010; #1 $display("w5=%b w7=%b", w5, w7);
  end
endmodule
"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for element in 0..4 {
        assert_eq!(
            connections_of(&found, &format!("top.b5[{element}]")),
            [format!("w5[{element}]"), format!("v[1][{element}]")]
        );
    }
    for (element, bit) in [(1, 3), (0, 2)] {
        assert_eq!(
            connections_of(&found, &format!("top.b6[{element}]")),
            [format!("w7[{element}]"), format!("v[1][{bit}]")]
        );
    }
    let work = Scratch::new("iapyx-elab", "instance-array-packed-slice");
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in references() {
        let printed = match simulator {
            "iverilog" => run_iverilog(&source, work.path(), 0),
            _ => run_verilator(&source, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} reads the program: {error}"));
        assert_eq!(
            lines(&printed),
            ["w5=0110 w7=01", "w5=1011 w7=10"],
            "{simulator} {version}"
        );
    }
}

/// A share of a multidimensional packed slice that does not start and end
/// between elements, a port of three bits against elements of two, takes
/// its bits in their order, on an input and on an output (IEEE 1800 §7.4.1,
/// §11.5.1, §23.3.3).
#[test]
fn a_share_that_crosses_an_element_of_a_packed_slice_is_ordered_as_the_references_order_it() {
    let program = r#"module m(input [2:0] b, output [2:0] z); assign z = b; endmodule
module top;
  reg [2:0][1:0] p;
  wire [2:0][1:0] q;
  m u[1:0] (.b(p[2:0]), .z(q[2:0]));
  initial begin
    p = 6'b101100; #1 $display("u1=%b u0=%b q=%b", u[1].b, u[0].b, q);
    p = 6'b010011; #1 $display("u1=%b u0=%b q=%b", u[1].b, u[0].b, q);
  end
endmodule
"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for (element, share) in [(1, ["p[2]", "p[1][1]"]), (0, ["p[1][0]", "p[0]"])] {
        let output = share.map(|part| part.replace('p', "q"));
        assert_eq!(
            connections_of(&found, &format!("top.u[{element}]")),
            [
                format!("{{{}}}", share.join(", ")),
                format!("{{{}}}", output.join(", "))
            ]
        );
    }
    let work = Scratch::new("iapyx-elab", "instance-array-crossing-share");
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in references() {
        let printed = match simulator {
            "iverilog" => run_iverilog(&source, work.path(), 0),
            _ => run_verilator(&source, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} reads the program: {error}"));
        assert_eq!(
            lines(&printed),
            ["u1=010 u0=011 q=010011", "u1=101 u0=100 q=101100"],
            "{simulator} {version}"
        );
    }
}

/// Verilator runs both inputs. Icarus stops in elaboration, on an assertion
/// for the indexed slice and on an unsupported unpacked formal for the call.
#[test]
fn instance_array_inputs_with_a_single_word_slice_or_an_unpacked_argument() {
    let cases = [
        (
            r#"module top;
  reg [4:3][2:1] p;
  reg [2:0] idx;
  wire [1:0] y;
  buf g[1:0](y, p[idx +: 1]);
  initial begin
    p = 4'b1001;
    idx = 3; #1 $display("y=%b", y);
    idx = 4; #1 $display("y=%b", y);
  end
endmodule
"#,
            ["p[idx +: 1][0][2]", "p[idx +: 1][0][1]"],
            &["y=01", "y=10"][..],
            "failed assertion prefix_indices.size()+1",
        ),
        (
            r#"module top;
  function automatic [1:0] f(input logic [1:0] a[0:1]);
    f = a[1];
  endfunction
  logic [1:0] x[0:3];
  wire [1:0] y;
  buf g[1:0](y, f(x[1:2]));
  initial begin
    x[1] = 2'b01; x[2] = 2'b10;
    #1 $display("y=%b", y);
  end
endmodule
"#,
            ["f(x[1:2])[1]", "f(x[1:2])[0]"],
            &["y=10"][..],
            "Subroutine ports with unpacked dimensions are not yet supported",
        ),
    ];
    let work = Scratch::new("iapyx-elab", "instance-array-slice-inputs");
    let references = references();
    for (index, (program, inputs, expected, refusal)) in cases.into_iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{}", found.render());
        for (element, input) in [1, 0].into_iter().zip(inputs) {
            assert_eq!(
                connections_of(&found, &format!("top.g[{element}]")),
                [format!("y[{element}]"), input.to_owned()]
            );
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                // Keep any core file from the assertion in the scratch directory.
                let compiled = Command::new(simulator)
                    .current_dir(work.path())
                    .args(reference_flags(simulator, Language::SystemVerilog))
                    .arg(&source)
                    .output()
                    .expect("run Icarus Verilog");
                let stderr = String::from_utf8_lossy(&compiled.stderr);
                assert!(
                    !compiled.status.success() && stderr.contains(refusal),
                    "{version}: {stderr}"
                );
            } else {
                let printed = run_verilator(&source, work.path(), index)
                    .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
                assert_eq!(lines(&printed), expected, "{simulator} {version}");
            }
        }
    }
}

/// A program both references refuse: its name, its text, what elaboration
/// reports of it, and whether Icarus Verilog reads it or refuses it with a
/// message, and Verilator the same.
type Refused = (
    &'static str,
    String,
    Vec<(String, String)>,
    Result<(), &'static str>,
    Result<(), &'static str>,
);

/// What an instance array refuses of a call or of a word, as both
/// references refuse it: a call of another width than the port or the port
/// times the elements, a call as the output of a gate array, a task or a
/// system task called as an actual, and an unpacked array, whole or with a
/// dimension left unindexed, `m[1]`. Each is refused by elaboration where the
/// connection or the call stands, once.
#[test]
fn an_actual_of_an_instance_array_the_references_refuse_is_refused_as_elaboration_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-calls-refused");
    let program = |instances: &str| {
        format!(
            "module top;\n\
             wire [1:0] a, y, two;\n\
             wire [1:0] words [1:0];\n\
             wire [1:0] m [1:0][1:0];\n\
             function [1:0] f(input [1:0] x);\n  f = ~x;\nendfunction\n\
             function [3:0] g(input [1:0] x);\n  g = {{x, x}};\nendfunction\n\
             task t;\n  $display(\"t\");\nendtask\n\
             assign a = 2'b01;\n\
             {instances}\n\
             endmodule\n"
        )
    };
    let width = "a terminal of a gate array of 2 gates takes `1` bit, to each gate, or `2` bits, \
                 split between them, and `g(a)` has 4";
    let section = " (IEEE 1364-2005 clauses 7, 8, §12.1; IEEE 1800 clauses 23, 28, 29) is not \
                   elaborated yet";
    // What elaboration reports of the instance `instances`: one error,
    // `message`, where its `needle` stands.
    let reported = |instances: &str, needle: &str, message: String| {
        vec![(place(&program(instances), needle), message)]
    };
    let cases: [Refused; 6] = [
        (
            "a call of another width",
            program("and h[1:0] (y, g(a), a);\n"),
            reported("and h[1:0] (y, g(a), a);\n", "g(a), a)", width.to_owned()),
            Err("Expression width 4 does not match width 2 of logic gate array"),
            Err(
                "Gate primitive connection expects 2 bits or 1 bit on the gate port, but the \
                 connection generates 4 bits",
            ),
        ),
        (
            "a call as the output of a gate array",
            program("and k[1:0] (f(a), a, a);\n"),
            reported(
                "and k[1:0] (f(a), a, a);\n",
                "f(a), a, a)",
                "`f(a)` cannot take the output of the gate".to_owned(),
            ),
            Err("expression not valid in assign l-value: f(a)"),
            Err("syntax error, unexpected '('"),
        ),
        (
            "a task called as an actual",
            program("and t1[1:0] (two, t(), a);\n"),
            reported(
                "and t1[1:0] (two, t(), a);\n",
                "t(), a)",
                "`t` is a task and cannot be called in an expression".to_owned(),
            ),
            Err("No function named `t' found in this context (top)"),
            Err("Cannot call a task/void-function as a function: 't'"),
        ),
        (
            "a system task called as an actual",
            program("and s1[1:0] (two, $display(a), a);\n"),
            reported(
                "and s1[1:0] (two, $display(a), a);\n",
                "$display(a)",
                "`$display` is a system task and cannot be called in an expression".to_owned(),
            ),
            Err("System function $display not defined in system table"),
            Err("syntax error, unexpected $display"),
        ),
        (
            "an unpacked array as a whole",
            program("buf gw[1:0] (y, words);\n"),
            reported(
                "buf gw[1:0] (y, words);\n",
                "words);",
                format!("an actual of an instance array of another kind, `words`{section}"),
            ),
            Err("Array words needs an array index here"),
            Err("Illegal assignment: types are not assignment compatible"),
        ),
        (
            "a word with a dimension left unindexed",
            program("buf gp[1:0] (y, m[1]);\n"),
            reported(
                "buf gp[1:0] (y, m[1]);\n",
                "m[1]);",
                format!("an actual of an instance array of another kind, `m[1]`{section}"),
            ),
            Err("needs 2 indices, but got only 1"),
            Err("unpacked aggregate and integral type"),
        ),
    ];
    for (index, (name, program, reported, icarus, verilator)) in cases.iter().enumerate() {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let found = errors_without_notes(program, language)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(found, *reported, "{name}, {language:?}");
            let source = work.path().join(format!("case{index}.v"));
            fs::write(&source, program).expect("the source");
            for (simulator, _, version) in &references {
                let expected = if *simulator == "iverilog" {
                    icarus
                } else {
                    verilator
                };
                let Err(message) = expected else {
                    panic!("{simulator} {version} reads {name}; make the record again");
                };
                let flags = reference_flags(simulator, language);
                let model = work.path().join(format!("case{index}.vvp"));
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                assert!(
                    !accepted && printed.contains(message),
                    "{simulator} {version}, {language:?}: reads {name} otherwise than \
                     docs/elaboration-coverage.md records; make the record again: {printed}"
                );
            }
        }
    }
}

/// A word selected with a variable index cannot take the value of an output,
/// as a bit of a vector cannot (IEEE 1800 Annex A.8.3): elaboration refuses
/// it at the select, as Icarus Verilog 13.0 does, and Verilator 5.054 reads
/// it. A function that returns a real gives its call no bits: elaboration
/// reports the call where it stands, Verilator 5.054 refuses the connection
/// for its 64 bits, and Icarus Verilog 13.0 compiles the program and stops
/// its model on an assertion of its own; the record of a real operand of an
/// actual of an instance array has the row.
#[test]
fn a_driven_word_and_a_call_of_a_real_follow_the_recorded_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-words-apart");
    let section = " (IEEE 1364-2005 clauses 7, 8, §12.1; IEEE 1800 clauses 23, 28, 29) is not \
                   elaborated yet";
    // A word selected with a variable index as the output of a gate array.
    let program = "module top;\n\
                   wire [1:0] a, y;\n\
                   wire [1:0] words [1:0];\n\
                   integer i;\n\
                   assign a = 2'b01;\n\
                   initial i = 1;\n\
                   buf gwdv[1:0] (words[i], a);\n\
                   endmodule\n";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let reported =
            errors_without_notes(program, language).expect("the parser reads the program");
        assert_eq!(
            reported,
            [(
                place(program, "words[i], a)"),
                "bit select `words[i]` driven by an instance array requires a known constant \
                 index"
                    .to_owned()
            )],
            "{language:?}"
        );
        let source = work.path().join("driven.v");
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, language);
            let (accepted, printed) =
                reference_stderr(simulator, &flags, &source, &work.path().join("driven.vvp"));
            if *simulator == "iverilog" {
                assert!(
                    !accepted
                        && printed.contains(
                            "A reference to a net or variable (`i') is not allowed in a constant \
                             expression"
                        ),
                    "{simulator} {version}, {language:?}: reads a word selected with a variable \
                     index as an output otherwise than docs/elaboration-coverage.md records; \
                     make the record again: {printed}"
                );
            } else {
                assert!(
                    accepted,
                    "{simulator} {version}, {language:?}: refuses a word selected with a \
                     variable index as an output otherwise than docs/elaboration-coverage.md \
                     records; make the record again: {printed}"
                );
            }
        }
    }
    // A function that returns a real.
    let program = "module top;\n\
                   wire [1:0] a, y;\n\
                   function real fr(input [1:0] x);\n  fr = 1.5;\nendfunction\n\
                   assign a = 2'b01;\n\
                   and gr[1:0] (y, fr(a), a);\n\
                   initial #1 $display(\"y=%b\", y);\n\
                   endmodule\n";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let reported =
            errors_without_notes(program, language).expect("the parser reads the program");
        assert_eq!(
            reported,
            [(
                place(program, "fr(a), a)"),
                format!("an actual of an instance array of another kind, `fr(a)`{section}")
            )],
            "{language:?}"
        );
        let source = work.path().join("real.v");
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "verilator" {
                let flags = reference_flags(simulator, language);
                let (accepted, printed) =
                    reference_stderr(simulator, &flags, &source, &work.path().join("real.vvp"));
                assert!(
                    !accepted
                        && printed.contains(
                            "Gate primitive connection expects 2 bits or 1 bit on the gate port, \
                             but the connection generates 64 bits"
                        ),
                    "{simulator} {version}, {language:?}: reads a call of a real otherwise \
                     than docs/elaboration-coverage.md records; make the record again: {printed}"
                );
                continue;
            }
            let generation = match language {
                Language::Verilog2005 => "-g2005",
                Language::SystemVerilog => "-g2012",
            };
            match run_iverilog_as(generation, &source, work.path(), 3) {
                Err(error) if error.contains("vvp did not end cleanly") => {}
                Err(error) => panic!(
                    "{simulator} {version}, {language:?}: reads a call of a real otherwise \
                     than docs/elaboration-coverage.md records; make the record again: {error}"
                ),
                Ok(printed) => panic!(
                    "{simulator} {version}, {language:?}: runs a program of a call of a real \
                     otherwise than docs/elaboration-coverage.md records; make the record \
                     again: {printed}"
                ),
            }
        }
    }
}
