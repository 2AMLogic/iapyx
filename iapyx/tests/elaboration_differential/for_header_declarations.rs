//! The header of a `for` holds several declarations, each with a type of
//! its own (IEEE 1800-2017 §12.7.1, Annex A.6.8 `for_initialization`,
//! `for_variable_declaration`): a data type with its name after a comma
//! starts the next declaration, and a name alone goes on with the one
//! before it. A type named by a typedef was read as a variable of the
//! declaration before it, so the name after it was a syntax error (#1510).
//!
//! Verilator 5.054 runs such a loop as written. Icarus Verilog 13.0 refuses
//! every header that declares more than one variable, which
//! `docs/elaboration-coverage.md` records for two variables of one type;
//! the row for a second type is under `elaboration-coverage/disagreements/`.
//! The references part the other way on a declaration after an assignment,
//! which the grammar does not derive: Verilator reads it, and it is an
//! error here as it is in Icarus Verilog. That row is there too.

use super::*;

/// Loops whose header declares variables of more than one type: a type
/// named by a typedef after a comma, a name alone after it, which is a
/// variable of that type, a type that is a keyword after those, an unpacked
/// array type named by a typedef, and a `byte` that wraps as one.
const PROGRAM: &str = concat!(
    "module top;\n",
    "  typedef int row_t[2];\n",
    "  typedef byte b_t;\n",
    "  row_t src;\n",
    "  initial begin\n",
    "    src[0] = 1;\n",
    "    src[1] = 2;\n",
    "    for (int i = 0, b_t k = 2; i < 2; i++) $display(\"a %0d %0d\", i, k);\n",
    "    for (int i = 0, j = 1, b_t k = 2, m = 3, bit c = 1; i < 1; i++)\n",
    "      $display(\"b %0d %0d %0d %0d %0d\", i, j, k, m, c);\n",
    "    for (int i = 0, row_t r = src; i < 1; i++) $display(\"c %0d %0d\", r[0], r[1]);\n",
    "    for (int i = 0, b_t k = 127, m = 126; i < 1; i++) begin\n",
    "      k++;\n",
    "      m++;\n",
    "      $display(\"d %0d %0d\", k, m);\n",
    "    end\n",
    "  end\n",
    "endmodule\n",
);

/// Elaboration lowers each loop with the initializers of every declaration
/// in the order written, each once, and Verilator 5.054 prints what the
/// loops so lowered give: `k` and `m` are bytes, so 127 wraps to -128 and
/// 126 steps to 127. Icarus Verilog 13.0 refuses each header.
#[test]
fn for_header_declarations_of_several_types_run_as_verilator_runs_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-header-declarations");
    let statements = [
        "src[0] = 1;",
        "src[1] = 2;",
        "for (begin i = 0; k = 2; end; i < 2; i = i + 1) $display(\"a %0d %0d\", i, k);",
        concat!(
            "for (begin i = 0; j = 1; k = 2; m = 3; c = 1; end; i < 1; i = i + 1) ",
            "$display(\"b %0d %0d %0d %0d %0d\", i, j, k, m, c);"
        ),
        "for (begin i = 0; r = src; end; i < 1; i = i + 1) $display(\"c %0d %0d\", r[0], r[1]);",
        concat!(
            "for (begin i = 0; k = 127; m = 126; end; i < 1; i = i + 1) ",
            "begin k = k + 1; m = m + 1; $display(\"d %0d %0d\", k, m); end"
        ),
    ];
    assert_eq!(
        lowered_statements(PROGRAM),
        [format!("begin {} end", statements.join(" ")).as_str()]
    );
    let source = work.path().join("case0.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        if *simulator == "iverilog" {
            let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
            assert!(
                !accepted
                    && printed.contains("syntax error")
                    && printed.contains("Incomprehensible for loop"),
                "Icarus Verilog {version} reads a `for` header that declares a second type \
                 otherwise than docs/elaboration-coverage/disagreements/ records: {printed}"
            );
        } else {
            let printed = run_verilator(&source, work.path(), index)
                .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
            assert_eq!(
                lines(&printed),
                ["a 0 2", "a 1 2", "b 0 1 2 3 1", "c 1 2", "d -128 127"],
                "verilator {version} reads a `for` header that declares a second type \
                 otherwise than docs/elaboration-coverage/disagreements/ records"
            );
        }
    }
}

/// The initialization of a `for` header is a list of assignments or a list
/// of declarations (IEEE 1800-2017 Annex A.6.8 `for_initialization`), and
/// no production has a declaration after an assignment. It is one error
/// here, where the declaration starts, whatever the form of its type.
/// Icarus Verilog 13.0 refuses the header too. Verilator 5.054 reads it and
/// runs the loop with the variable declared.
#[test]
fn a_declaration_after_an_assignment_in_a_for_header_is_refused_where_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-header-mixed");
    for (index, declaration) in ["b_t k = 2", "int k = 2", "var b_t k = 2"]
        .into_iter()
        .enumerate()
    {
        let program = format!(
            "module top;\n\
             \x20 typedef byte b_t;\n\
             \x20 int i;\n\
             \x20 initial for (i = 0, {declaration}; i < 2; i++) $display(\"%0d %0d\", i, k);\n\
             endmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&program);
        assert_eq!(
            parsed.render("top.sv"),
            format!(
                "top.sv:{}: error: a declaration cannot follow an assignment in the \
                 initialization of a `for` header (IEEE 1800 Annex A.6.8)\n",
                place(&program, declaration)
            ),
            "{program}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
                assert!(
                    !accepted && printed.contains("syntax error"),
                    "`{declaration}`: Icarus Verilog {version} reads a declaration after an \
                     assignment otherwise than docs/elaboration-coverage/disagreements/ \
                     records: {printed}"
                );
            } else {
                let printed = run_verilator(&source, work.path(), index)
                    .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
                assert_eq!(
                    lines(&printed),
                    ["0 2", "1 2"],
                    "`{declaration}`: verilator {version} reads a declaration after an \
                     assignment otherwise than docs/elaboration-coverage/disagreements/ records"
                );
            }
        }
    }
}

/// A variable of a `for` header is `variable_identifier = expression` (IEEE
/// 1800-2017 Annex A.6.8 `for_variable_declaration`), so a dimension after
/// the name is an error at its `[`, whichever declaration and whichever name
/// of it has one. Both references refuse each header, Verilator 5.054 at the
/// same bracket. With the array type named by a typedef the header is read
/// here and by Verilator.
#[test]
fn a_dimension_after_a_name_in_a_for_header_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-header-dimensions");
    let path = work.path().join("top.sv");
    for (header, control) in [
        ("b_t k[2] = src, int i = 0", "row_t k = src, int i = 0"),
        ("int i = 0, b_t k[2] = src", "int i = 0, row_t k = src"),
        (
            "int i = 0, var b_t k[2] = src",
            "int i = 0, var row_t k = src",
        ),
        (
            "int i = 0, b_t m = 1, k[2] = src",
            "int i = 0, b_t m = 1, row_t k = src",
        ),
    ] {
        for (header, valid) in [(header, false), (control, true)] {
            let program = format!(
                "module top;\n\
                 \x20 typedef byte b_t;\n\
                 \x20 typedef b_t row_t[2];\n\
                 \x20 row_t src;\n\
                 \x20 initial for ({header}; i < 1; i++) $display(\"%0d\", k[0]);\n\
                 endmodule\n"
            );
            let parsed = Language::SystemVerilog.parse(&program);
            assert_eq!(
                parsed.is_ok(),
                valid,
                "{program}{}",
                parsed.render("top.sv")
            );
            let bracket = place(&program, if valid { "src;" } else { "[2] = " });
            if !valid {
                assert_eq!(
                    parsed.render("top.sv"),
                    format!(
                        "top.sv:{bracket}: error: a variable declared in a `for` header takes \
                         no dimension after its name (IEEE 1800 Annex A.6.8)\n"
                    ),
                    "{program}"
                );
            }
            fs::write(&path, &program).expect("the source");
            for (simulator, _, version) in &references {
                let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
                if *simulator == "iverilog" {
                    // It refuses each control too, for its second variable.
                    assert!(
                        !accepted && stderr.contains("syntax error"),
                        "{version}: {program}{stderr}"
                    );
                } else {
                    assert_eq!(accepted, valid, "{version}: {program}{stderr}");
                    assert!(
                        valid || stderr.contains(&format!("top.sv:{bracket}: syntax error")),
                        "{version}: {program}{stderr}"
                    );
                }
            }
        }
    }
}

/// A variable of a `for` header is `variable_identifier = expression` (IEEE
/// 1800-2017 §12.7.1, Annex A.6.8 `for_variable_declaration`), so a name
/// without its initializer is an error, in the first declaration and in a
/// later one, and for a name that goes on with the type before it. Both
/// references refuse each header, in an `initial`, in a constant function
/// and in a branch that is not generated; Verilator 5.054 names the token
/// where the `=` is missing, and the error here is at the name before it.
/// With the initializer the header is read here and by Verilator.
#[test]
fn a_missing_initializer_in_a_for_header_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-header-initializers");
    let path = work.path().join("top.sv");
    let initial = |header: &str| {
        format!(
            "module top;\n\
             \x20 typedef byte b_t;\n\
             \x20 initial for ({header}; i < 1; i++) $display(\"%0d\", i);\n\
             endmodule\n"
        )
    };
    let constant = |header: &str| {
        format!(
            "module top;\n\
             \x20 typedef byte b_t;\n\
             \x20 function automatic int f();\n\
             \x20   for ({header}; i < 1; i++) return int'(k);\n\
             \x20   return -1;\n\
             \x20 endfunction\n\
             \x20 localparam int P = f();\n\
             \x20 if (P == 0) begin : zero wire hit; end\n\
             \x20 if (P == 2) begin : two wire hit; end\n\
             endmodule\n"
        )
    };
    let inactive = |header: &str| {
        format!(
            "module top;\n\
             \x20 typedef byte b_t;\n\
             \x20 if (0) begin : off\n\
             \x20   initial for ({header}; i < 1; i++) ;\n\
             \x20 end\n\
             endmodule\n"
        )
    };
    // The program, the text from the name without an initializer, and the
    // program with it.
    for (program, name, control) in [
        (initial("int i"), "i; i <", initial("int i = 0")),
        (
            initial("int i = 0, b_t k"),
            "k; i <",
            initial("int i = 0, b_t k = 2"),
        ),
        (
            initial("int i = 0, b_t k = 2, m"),
            "m; i <",
            initial("int i = 0, b_t k = 2, m = 3"),
        ),
        (
            initial("b_t k, int i = 0"),
            "k, int",
            initial("b_t k = 2, int i = 0"),
        ),
        (
            constant("int i = 0, b_t k"),
            "k; i <",
            constant("int i = 0, b_t k = 2"),
        ),
        (
            inactive("int i = 0, b_t k"),
            "k; i <",
            inactive("int i = 0, b_t k = 2"),
        ),
    ] {
        let at = program.find(name).expect("the name is in the program");
        assert_eq!(
            Language::SystemVerilog.parse(&program).render("top.sv"),
            format!(
                "top.sv:{}: error: a variable declared in a `for` header requires an \
                 initializer (IEEE 1800 §12.7.1)\n",
                line_column(&program, at)
            ),
            "{program}"
        );
        if let Err(error) = ours(&control, Language::SystemVerilog) {
            panic!("{control}{error}");
        }
        for (program, valid) in [(&program, false), (&control, true)] {
            fs::write(&path, program).expect("the source");
            for (simulator, _, version) in &references {
                let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
                if *simulator == "iverilog" {
                    // It reads one variable alone, and refuses each header
                    // that declares a second.
                    let one = !program.contains("b_t k");
                    assert_eq!(accepted, valid && one, "{version}: {program}{stderr}");
                } else {
                    assert_eq!(accepted, valid, "{version}: {program}{stderr}");
                    // The token after the name, which is one letter.
                    let next = line_column(program, at + 1);
                    assert!(
                        valid || stderr.contains(&format!("top.sv:{next}: syntax error")),
                        "{version}: {program}{stderr}"
                    );
                }
            }
        }
    }
}

/// A `for` header declares with a complete data type (IEEE 1800-2017 Annex
/// A.2.2.1, A.6.8): a struct and a union with a member. Both
/// references refuse each malformed type, and Verilator 5.054 at the token
/// reported here. The complete type is read here and by Verilator, which runs
/// no constant function with such a type, so the loop is in an `initial`.
#[test]
fn a_malformed_type_in_a_for_header_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-header-types");
    let path = work.path().join("top.sv");
    let program = |ty: &str| {
        format!(
            "module top;\n\
             \x20 initial for (int i = 0, {ty} k = 2; i < 1; i++) $display(\"%0d\", $bits(k));\n\
             endmodule\n"
        )
    };
    // The malformed type, the text from the token reported, and the type
    // as it is complete.
    for (ty, at, control) in [
        ("struct packed", "k = 2", "struct packed {byte b;}"),
        ("union packed", "k = 2", "union packed {byte b;}"),
        ("struct packed {}", "} k", "struct packed {byte b;}"),
    ] {
        let (malformed, control) = (program(ty), program(control));
        let place = line_column(&malformed, malformed.find(at).expect("the token"));
        let ours_found = Language::SystemVerilog.parse(&malformed).render("top.sv");
        assert!(
            ours_found.starts_with(&format!("top.sv:{place}: error: "))
                && ours_found.lines().count() == 1,
            "{malformed}{ours_found}"
        );
        assert!(Language::SystemVerilog.parse(&control).is_ok(), "{control}");
        for (program, valid) in [(&malformed, false), (&control, true)] {
            fs::write(&path, program).expect("the source");
            for (simulator, _, version) in &references {
                let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
                // Icarus Verilog refuses a header that declares two variables.
                let reads = valid && *simulator != "iverilog";
                assert_eq!(accepted, reads, "{version}: {program}{stderr}");
                assert!(
                    valid
                        || *simulator == "iverilog"
                        || stderr.contains(&format!("top.sv:{place}: syntax error")),
                    "{version}: {program}{stderr}"
                );
            }
        }
    }
}
