//! The lexer, the lossless tree, the parser's shapes and its recovery.

mod common;

use common::{assert_nesting_reported, delays, position, tree_depth};
use iapyx_syntax::ast::{self, AstNode, Expr, Item, Stmt, StmtKind};
use iapyx_syntax::{
    dump,
    green::TreeBuilder,
    lex, parse, GreenElement, GreenNode, Language,
    SyntaxKind::{self, *},
    SyntaxNode, TextRange, TextSize,
};

fn kinds(source: &str) -> Vec<SyntaxKind> {
    lex(source)
        .tokens
        .iter()
        .map(|token| token.kind)
        .filter(|kind| !kind.is_trivia())
        .collect()
}

fn trivia_kinds(source: &str) -> Vec<SyntaxKind> {
    lex(source)
        .tokens
        .iter()
        .map(|token| token.kind)
        .filter(|kind| kind.is_trivia())
        .collect()
}

fn ok(source: &str) -> iapyx_syntax::Parse {
    let parse = parse(source);
    eprintln!("{}", parse.render("test.v"));
    assert!(
        parse.is_ok(),
        "unexpected diagnostics:\n{}",
        parse.render("test.v")
    );
    parse
}

#[test]
fn the_public_parser_entry_point_reads_verilog_2005() {
    use iapyx_syntax::parser::parse;

    let source = "module m; wire logic; endmodule";
    let parsed = parse(source);
    assert!(parsed.is_ok());
    assert_eq!(parsed.syntax().text(), source);
    assert!(!iapyx_syntax::parse_systemverilog(source).is_ok());
}

#[test]
fn every_operator_of_the_standard_is_one_token() {
    let source = "+ - * / % ** << >> <<< >>> < <= > >= == != === !== ==? !=? \
                  && || ! ~ & | ^ ~& ~| ~^ ^~ = ? : +: -: -> => *>";
    assert_eq!(
        kinds(source),
        vec![
            PLUS,
            DASH,
            STAR,
            SLASH,
            PERCENT,
            POW,
            SHL,
            SHR,
            ASHL,
            ASHR,
            LT,
            LE,
            GT,
            GE,
            EQ2,
            NE,
            EQ3,
            NE3,
            EQ_QUESTION,
            NE_QUESTION,
            AND2,
            OR2,
            BANG,
            TILDE,
            AMP,
            PIPE,
            CARET,
            TILDE_AMP,
            TILDE_PIPE,
            TILDE_CARET,
            CARET_TILDE,
            EQ,
            QUESTION,
            COLON,
            PLUS_COLON,
            DASH_COLON,
            ARROW,
            EQ_GT,
            STAR_GT
        ]
    );
    assert_eq!(
        kinds("(){}[];,.@#$"),
        vec![
            LPAREN, RPAREN, LBRACE, RBRACE, LBRACKET, RBRACKET, SEMI, COMMA, DOT, AT, HASH, DOLLAR
        ]
    );
}

#[test]
fn a_based_number_is_three_tokens_with_white_space_between() {
    // IEEE 1364-2005 §2.5.1 lets white space stand between the size, the
    // base and the digits, which Icarus Verilog also reads.
    for text in [
        "8'hFF",
        "8 'h FF",
        "8'h FF",
        "8 'hFF",
        "'h3f",
        "32'hdead_beef",
        "4'sd15",
        "5'bxx_?z1",
    ] {
        let tokens = kinds(text);
        assert!(tokens.contains(&BASE), "{text}: {tokens:?}");
        assert_eq!(tokens.last(), Some(&BASED_DIGITS), "{text}: {tokens:?}");
        let parse = ok(&format!("module m; assign a = {text}; endmodule"));
        let number = ast::Number::cast(parse.syntax().descendant(NUMBER).unwrap()).unwrap();
        assert!(number.is_based(), "{text}");
        assert_eq!(number.text(), text);
    }
    assert_eq!(kinds("8'd 5"), vec![INT_NUMBER, BASE, BASED_DIGITS]);
    assert_eq!(kinds("'h3f 5"), vec![BASE, BASED_DIGITS, INT_NUMBER]);
    assert_eq!(
        kinds("1_000 1.5e-3 2e10 3.5E+2 1_000.5 '0 '1 'x 'z"),
        vec![
            INT_NUMBER,
            REAL_NUMBER,
            REAL_NUMBER,
            REAL_NUMBER,
            REAL_NUMBER,
            UNBASED,
            UNBASED,
            UNBASED,
            UNBASED
        ]
    );
}

#[test]
fn every_keyword_of_annex_b_is_a_keyword_and_no_other_word_is() {
    for keyword in [
        "always",
        "and",
        "assign",
        "automatic",
        "begin",
        "buf",
        "bufif0",
        "bufif1",
        "case",
        "casex",
        "casez",
        "cell",
        "cmos",
        "config",
        "deassign",
        "default",
        "defparam",
        "design",
        "disable",
        "edge",
        "else",
        "end",
        "endcase",
        "endconfig",
        "endfunction",
        "endgenerate",
        "endmodule",
        "endprimitive",
        "endspecify",
        "endtable",
        "endtask",
        "event",
        "for",
        "force",
        "forever",
        "fork",
        "function",
        "generate",
        "genvar",
        "highz0",
        "highz1",
        "if",
        "ifnone",
        "incdir",
        "include",
        "initial",
        "inout",
        "input",
        "instance",
        "integer",
        "join",
        "large",
        "liblist",
        "library",
        "localparam",
        "macromodule",
        "medium",
        "module",
        "nand",
        "negedge",
        "nmos",
        "nor",
        "noshowcancelled",
        "not",
        "notif0",
        "notif1",
        "or",
        "output",
        "parameter",
        "pmos",
        "posedge",
        "primitive",
        "pull0",
        "pull1",
        "pulldown",
        "pullup",
        "pulsestyle_ondetect",
        "pulsestyle_onevent",
        "rcmos",
        "real",
        "realtime",
        "reg",
        "release",
        "repeat",
        "rnmos",
        "rpmos",
        "rtran",
        "rtranif0",
        "rtranif1",
        "scalared",
        "showcancelled",
        "signed",
        "small",
        "specify",
        "specparam",
        "strong0",
        "strong1",
        "supply0",
        "supply1",
        "table",
        "task",
        "time",
        "tran",
        "tranif0",
        "tranif1",
        "tri",
        "tri0",
        "tri1",
        "triand",
        "trior",
        "trireg",
        "unsigned",
        "use",
        "uwire",
        "vectored",
        "wait",
        "wand",
        "weak0",
        "weak1",
        "while",
        "wire",
        "wor",
        "xnor",
        "xor",
    ] {
        assert!(kinds(keyword)[0].is_keyword(), "{keyword}");
        assert!(SyntaxKind::from_keyword(keyword).is_some());
    }
    // SystemVerilog keywords are plain identifiers in Verilog-2005.
    for identifier in [
        "logic",
        "bit",
        "int",
        "string",
        "class",
        "do",
        "typedef",
        "enum",
        "struct",
        "packed",
        "final",
        "var",
        "return",
        "void",
        "assert",
        "property",
        "cover",
        "import",
        "program",
        "interface",
        "package",
        "always_ff",
        "unique",
        "priority",
        "inside",
        "this",
    ] {
        assert_eq!(kinds(identifier), vec![IDENT], "{identifier}");
    }
}

/// A design element without its closing keyword is still open at the
/// directives before the token that ends it; a closed one is not.
#[test]
fn an_unterminated_design_element_holds_the_directives_before_its_end() {
    for (open, close, kind) in [
        ("module m;", "endmodule", MODULE_DECL),
        ("interface i;", "endinterface", INTERFACE_DECL),
        ("program p;", "endprogram", PROGRAM_DECL),
        ("package pk;", "endpackage", PACKAGE_DECL),
        ("checker c;", "endchecker", CHECKER_DECL),
        (
            "primitive u(output o, input i); table 0 : 1; endtable",
            "endprimitive",
            UDP_DECL,
        ),
        ("config c; design top;", "endconfig", CONFIG_DECL),
    ] {
        for next in ["", "package after; endpackage\n"] {
            // A configuration reads on to its `endconfig` or the end of the file.
            if kind == CONFIG_DECL && !next.is_empty() {
                continue;
            }
            let element = |close: &str| {
                let text =
                    format!("{open}{close}\n`timescale 1ns/1ps\n// a\n`resetall\n// b\n{next}");
                let parse = Language::SystemVerilog.parse(&text);
                assert_eq!(parse.syntax().text(), text);
                let node = parse
                    .syntax()
                    .descendants()
                    .find(|node| node.kind() == kind);
                (node.unwrap().text().to_string(), parse.diagnostics().len())
            };
            let held = format!("{open}\n`timescale 1ns/1ps\n// a\n`resetall");
            assert_eq!(element(""), (held, 1), "{open}");
            let closed = format!(" {close}");
            assert_eq!(element(&closed), (format!("{open}{closed}"), 0), "{open}");
        }
    }
}

#[test]
fn comments_strings_and_directives_are_trivia() {
    assert_eq!(
        trivia_kinds("// line\n/* block */\n`timescale 1ns/1ps\n`resetall\n"),
        vec![COMMENT, NEWLINE, COMMENT, NEWLINE, DIRECTIVE, NEWLINE, DIRECTIVE, NEWLINE]
    );
    assert_eq!(
        kinds("\"a \\\"b\\\" c\" $display \\bus+name a_b$x"),
        vec![STRING, SYSTEM_IDENT, ESCAPED_IDENT, IDENT]
    );
    // A text macro substitution is a token, not a directive.
    assert_eq!(
        lex("`WIDTH `define X 1\n`undef X\n`ifdef A\n`else\n`endif\n")
            .tokens
            .iter()
            .map(|t| t.kind)
            .collect::<Vec<_>>(),
        vec![
            MACRO_CALL, WHITESPACE, DIRECTIVE, NEWLINE, DIRECTIVE, NEWLINE, DIRECTIVE, NEWLINE,
            DIRECTIVE, NEWLINE, DIRECTIVE, NEWLINE
        ]
    );
    // A comment before the net type is within the directive, and one after
    // it, or one that spans lines, is not.
    assert_eq!(
        trivia_kinds("`default_nettype /* a *//**/ none // b\n"),
        vec![DIRECTIVE, WHITESPACE, COMMENT, NEWLINE]
    );
    assert_eq!(
        trivia_kinds("`default_nettype none/* a */\n"),
        vec![DIRECTIVE, COMMENT, NEWLINE]
    );
    assert_eq!(
        trivia_kinds("`default_nettype /* a\n */\n"),
        vec![DIRECTIVE, WHITESPACE, COMMENT, NEWLINE]
    );
    // The directive ends with its net type: a `/*` within a line comment
    // after it opens no block comment that hides the next line, and another
    // directive on the line is one of its own.
    let directives = |source: &str| {
        lex(source)
            .tokens
            .iter()
            .filter(|token| token.kind == DIRECTIVE)
            .map(|token| {
                source[token.range.start.as_usize()..token.range.end.as_usize()].to_owned()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        directives("`default_nettype /*a*/ wire // /*\n`default_nettype none\n// */\n"),
        ["`default_nettype /*a*/ wire", "`default_nettype none"]
    );
    assert_eq!(
        directives(
            "`default_nettype /*a*/ none `resetall\n`default_nettype tri `default_nettype none\n"
        ),
        [
            "`default_nettype /*a*/ none",
            "`resetall",
            "`default_nettype tri",
            "`default_nettype none"
        ]
    );
    assert_eq!(
        directives("`default_nettype /*a*/ // none\n`default_nettype `resetall\n"),
        ["`default_nettype", "`default_nettype", "`resetall"]
    );
    for first in [
        "`default_nettype wire",
        "`resetall",
        "`celldefine",
        "`endcelldefine",
        "`unconnected_drive /* pull0 */ pull1",
        "`nounconnected_drive",
        "`begin_keywords \"1800-2012\"",
        "`end_keywords",
        "`timescale 1ns/1ps",
        "`timescale /*a*/ 10 ns /*b*/ / /*c*/ 1 ps",
        "`default_decay_time 5_0",
        "`default_decay_time infinite",
        "`default_trireg_strength 36",
        "`delay_mode_distributed",
        "`delay_mode_path",
        "`delay_mode_unit",
        "`delay_mode_zero",
    ] {
        let source = format!("{first} `default_nettype none");
        assert_eq!(directives(&source), [first, "`default_nettype none"]);
        assert_eq!(
            trivia_kinds(&format!("{first}/* a */`resetall")),
            [DIRECTIVE, COMMENT, DIRECTIVE],
            "{first}"
        );
    }
    // A `define` body keeps its line continuations.
    assert_eq!(
        lex("`define M(x) \\\n  (x + 1)\nmodule")
            .tokens
            .iter()
            .map(|t| t.kind)
            .collect::<Vec<_>>(),
        vec![DIRECTIVE, NEWLINE, KW_module]
    );
    // An attribute's `(*` is not a comment.
    assert_eq!(kinds("(* keep *)"), vec![LPAREN, STAR, IDENT, STAR, RPAREN]);
}

#[test]
fn the_tree_round_trips_the_source_exactly() {
    let sources = [
        "",
        "\n",
        "module m;\nendmodule\n",
        "  module\tm ; // comment\n\twire w ; /* block\n comment */ endmodule\r\n",
        "`timescale 1 ns / 1 ps\nmodule m #(parameter W = 8, parameter integer N = 2) (input [W-1:0] a, output logic y);\nendmodule",
        "module m; reg \\a signal with spaces ; initial $display(\"s\\\"t\", \\n 1'b0); endmodule",
        "module m; wire x = 'h ff; endmodule // trailing comment without newline",
        "module µ; // non-ASCII in a comment\nendmodule\n",
        "module m; reg a; initial a <= #5 b[3:0]; always @(posedge clk or negedge rst_n) if (!rst_n) q <= 0; endmodule",
    ];
    for source in sources {
        let parse = parse(source);
        assert_eq!(parse.syntax().text(), source, "{source:?}");
        let tokens: Vec<String> = parse
            .syntax()
            .descendant_tokens()
            .map(|token| token.text().to_string())
            .collect();
        assert_eq!(tokens.concat(), source, "{source:?}");
    }
}

#[test]
fn a_trailing_semicolon_is_outside_the_definition() {
    use Language::{SystemVerilog, Verilog2005};

    for (language, definition) in [
        (Verilog2005, "module m; endmodule"),
        (SystemVerilog, "module m; endmodule : m"),
        (SystemVerilog, "interface i; endinterface"),
        (SystemVerilog, "program p; endprogram : p"),
        (
            Verilog2005,
            "primitive inv(o, i); output o; input i; table 0 : 1; 1 : 0; endtable endprimitive",
        ),
        (
            SystemVerilog,
            "primitive inv(output o, input i); table 0 : 1; 1 : 0; endtable endprimitive : inv",
        ),
        (SystemVerilog, "config cfg; design m; endconfig : cfg"),
    ] {
        let source = format!("{definition}\n`default_nettype wire ;");
        let parsed = language.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("test.sv"));
        let root = parsed.syntax();
        assert_eq!(root.children().next().unwrap().text(), definition);
        assert_eq!(root.text(), source);
    }
}

#[test]
fn the_child_at_an_offset_is_the_one_whose_range_holds_it() {
    let source = "// first\nmodule m #(parameter N = 2) (input [N-1:0] a);\n\
                  wire b = a[0]; assign b = (a);\nendmodule\nmodule n; endmodule\n";
    for node in ok(source).syntax().descendants() {
        for offset in 0..=source.len() as u32 + 1 {
            let offset = TextSize::new(offset);
            assert_eq!(
                node.child_at(offset),
                node.children()
                    .find(|child| child.text_range().contains(offset)),
                "{:?} at {offset:?}",
                node.kind()
            );
        }
    }
}

#[test]
fn a_module_header_its_ports_and_parameters_read_through_the_typed_view() {
    let parsed = ok(
        "module counter #(parameter WIDTH = 8, DEPTH = 4, parameter integer T = 3) \
         (input wire clk, input rst_n, output reg [WIDTH-1:0] count, inout [7:0] bus, .named(x), {a, b});\n\
         endmodule",
    );
    let file = ast::SourceFile::cast(parsed.syntax()).unwrap();
    let modules: Vec<_> = file.descriptions().collect();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].name(), Some("counter"));
    let module = ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let header = module.header().unwrap();
    let params: Vec<_> = header.params().unwrap().assignments().collect();
    assert_eq!(
        params.iter().filter_map(|p| p.name()).collect::<Vec<_>>(),
        ["WIDTH", "DEPTH", "T"]
    );
    let ports: Vec<_> = header.ports().unwrap().ports().collect();
    assert_eq!(ports.len(), 6);
    let decl = ast::PortDecl::cast(ports[0].clone()).unwrap();
    assert_eq!(decl.direction(), Some("input"));
    assert_eq!(decl.net_type(), Some("wire"));
    assert_eq!(decl.names()[0].name(), Some("clk"));
    let count = ast::PortDecl::cast(ports[2].clone()).unwrap();
    assert_eq!(count.net_type(), Some("reg"));
    assert_eq!(count.range().unwrap().text(), "[WIDTH-1:0]");
    assert_eq!(
        ast::Port::cast(ports[4].clone()).unwrap().name(),
        Some("named")
    );
    assert_eq!(ports[4].text(), ".named(x)");
    assert_eq!(ports[5].text(), "{a, b}");
    assert!(dump(&parsed.syntax()).contains("PORT_DECL@"));
}

/// The parameter declarations a header's `#( ... )` list holds, one per
/// element (IEEE 1800-2017 §A.1.3.1), and an attribute instance before an
/// element or a declaration: it is no assignment of it, though its
/// specification is written `name = expression` as an assignment is, and it
/// does not hide the keyword that opens the declaration.
#[test]
fn a_header_parameter_list_keeps_its_declarations_apart_from_attributes() {
    let parsed = iapyx_syntax::parse_systemverilog(
        "module m #((* keep *) parameter J = 6, I = 7, localparam L = 1, parameter type T = logic)();\n\
         endmodule\n",
    );
    assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));
    let module = ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let list = module.header().unwrap().params().unwrap();
    let names: Vec<_> = list
        .assignments()
        .map(|assign| assign.name().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["J", "I", "L", "T"].map(str::to_owned));
    let declarations: Vec<_> = list.declarations().collect();
    let text = |index: usize| declarations[index].syntax().text();
    assert_eq!(text(0), "(* keep *) parameter J = 6");
    assert_eq!(declarations[0].keyword(), Some("parameter"));
    assert_eq!(text(1), "I = 7");
    assert_eq!(declarations[1].keyword(), None);
    assert_eq!(declarations[2].keyword(), Some("localparam"));
    assert!(declarations[3].is_type());

    let body = ok("module m;\n  (* keep, full_case = 1 *) parameter J = 6, I = 7;\nendmodule\n");
    let module = ast::ModuleDecl::cast(body.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let Item::Param(decl) = module.items().next().unwrap() else {
        panic!("a parameter declaration");
    };
    assert_eq!(decl.keyword(), Some("parameter"));
    let names: Vec<_> = decl
        .assignments()
        .map(|assign| assign.name().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["J", "I"].map(str::to_owned));
}

/// The `=` of an attribute's specification does not end the declaration,
/// so the words that follow the attribute are still read.
#[test]
fn an_attribute_with_a_value_does_not_hide_the_type_of_a_parameter() {
    let parsed = iapyx_syntax::parse_systemverilog(
        "module m #((* keep = 1 *) parameter type T = logic, (* keep = 1 *) parameter integer I = 1)();\nendmodule\n",
    );
    assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));
    let module = ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let list = module.header().unwrap().params().unwrap();
    let declarations: Vec<_> = list.declarations().collect();
    assert!(declarations[0].is_type());
    assert!(!declarations[1].is_type());
    assert_eq!(declarations[1].param_type(), Some("integer"));
}

#[test]
fn a_comma_before_the_close_of_a_parameter_port_list_is_an_error() {
    // The `module_parameter_port_list` of IEEE 1364-2005 A.1.3 and the
    // `parameter_port_list` of IEEE 1800-2017 A.1.3 put a comma between
    // two elements and none after the last. Icarus Verilog 13.0 and
    // Verilator 5.054 reject each of these headers, Verilator at the `)`.
    let rejected: [(Language, &str, &[&str]); 7] = [
        (
            Language::Verilog2005,
            "module m #(parameter N = 2,)(); endmodule",
            &["N"],
        ),
        (
            Language::Verilog2005,
            "module m #(parameter A = 1, B = 2,)(); endmodule",
            &["A", "B"],
        ),
        (
            Language::Verilog2005,
            "module m #(parameter N = 2 , )(); endmodule",
            &["N"],
        ),
        (
            Language::SystemVerilog,
            "module m #(parameter int P = 1,)(); endmodule",
            &["P"],
        ),
        (
            Language::SystemVerilog,
            "module m #(parameter A = 1, B = 2,)(); endmodule",
            &["A", "B"],
        ),
        (
            Language::SystemVerilog,
            "interface i #(parameter int P = 1,)(); endinterface",
            &["P"],
        ),
        (
            Language::SystemVerilog,
            "class C #(int N = 1,); endclass",
            &["N"],
        ),
    ];
    for (language, source, names) in rejected {
        let parsed = language.parse(source);
        let [diagnostic] = parsed.diagnostics() else {
            panic!(
                "expected one diagnostic in {source}:\n{}",
                parsed.render("t.v")
            );
        };
        assert_eq!(
            diagnostic.message, "expected a parameter after `,`",
            "{source}"
        );
        // The first `)` of each header closes its parameter port list.
        assert_eq!(
            diagnostic.range.start.as_usize(),
            source.find(')').unwrap(),
            "{source}"
        );
        assert_eq!(parsed.syntax().text_at(diagnostic.range), ")", "{source}");
        // The parameters before the comma are read, and no element stands
        // for the one the comma promised.
        let root = parsed.syntax();
        let read: Vec<_> = root
            .descendants()
            .filter(|node| node.kind() == PARAM_ASSIGN)
            .map(|node| node.child_node(NAME).unwrap().text().to_string())
            .collect();
        assert_eq!(read, names, "{source}\n{}", dump(&root));
        assert!(
            root.descendant(ERROR).is_none(),
            "{source}\n{}",
            dump(&root)
        );
        assert_eq!(root.text(), source);
    }

    // Each header is reported: the report of one does not hide the next.
    let source = "module a #(parameter N = 2,)(); endmodule\n\
                  module b #(parameter N = 2,)(); endmodule\n";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parsed = language.parse(source);
        let starts: Vec<_> = parsed
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.range.start.as_usize())
            .collect();
        let closes: Vec<_> = source.match_indices(",)").map(|(at, _)| at + 1).collect();
        assert_eq!(starts, closes, "{}", parsed.render("t.v"));
    }

    // A comma between two elements parses as before.
    for source in [
        "module m #(parameter A = 1, B = 2)(); endmodule",
        "module m #(parameter A = 1, parameter B = 2)(); endmodule",
    ] {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let parsed = language.parse(source);
            assert!(parsed.is_ok(), "{source}\n{}", parsed.render("t.v"));
        }
    }
    let class = "class D #(int N = 1, type T = int); endclass";
    let parsed = iapyx_syntax::parse_systemverilog(class);
    assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));
}

#[test]
fn an_empty_parameter_port_list_is_an_error_in_verilog_2005_alone() {
    // IEEE 1800-2017 A.1.3 has `#( )` as an alternative of
    // `parameter_port_list`; the `module_parameter_port_list` of
    // IEEE 1364-2005 A.1.3 has no empty form. Icarus Verilog 13.0 rejects
    // it in both languages and Verilator 5.054 accepts it in both.
    let message = "an empty parameter port list `#()` is not Verilog-2005";
    for source in [
        "module m #()(); endmodule",
        "module m #(); endmodule",
        "module m #( /* none */ ) (a); input a; endmodule",
        "macromodule m #()(); endmodule",
        "module a #()(); endmodule\nmodule b #(); endmodule\n",
    ] {
        let parsed = Language::Verilog2005.parse(source);
        assert!(!parsed.is_ok(), "{source}");
        let found: Vec<_> = parsed
            .diagnostics()
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.message.as_str(),
                    diagnostic.range.start.as_usize(),
                )
            })
            .collect();
        // Each list is reported at the `)` that closes it.
        let closes: Vec<_> = source
            .match_indices('#')
            .map(|(hash, _)| (message, hash + source[hash..].find(')').unwrap()))
            .collect();
        assert_eq!(found, closes, "{}", parsed.render("t.v"));
        let root = parsed.syntax();
        assert!(
            root.descendant(ERROR).is_none(),
            "{source}\n{}",
            dump(&root)
        );
        // A port list after `#()` is still read.
        assert_eq!(
            root.descendant(PORT_LIST).is_some(),
            source.contains(") (a)") || source.contains("#()()"),
            "{source}\n{}",
            dump(&root)
        );
        assert_eq!(root.text(), source);

        let parsed = Language::SystemVerilog.parse(source);
        assert!(parsed.is_ok(), "{source}\n{}", parsed.render("t.sv"));
    }
    let class = "class C #(); endclass";
    let parsed = iapyx_syntax::parse_systemverilog(class);
    assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));
    // An instance's empty override list is another production.
    let instance = "module top; DFF #() u (.d(d)); endmodule";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parsed = language.parse(instance);
        assert!(parsed.is_ok(), "{}", parsed.render("t.v"));
    }
}

#[test]
fn ansi_port_declarations_of_verilog_2005_keep_the_names_after_the_first() {
    // IEEE 1364-2005 §12.3.3, §A.1.3: one direction declares several
    // ports, and each name after the first is a declarator of the tree
    // shape IEEE 1800 gives it, with no direction of its own.
    let source = "module m(input a, b, output reg [7:0] y, z);\nendmodule\n";
    let parsed = ok(source);
    let port_list = |parsed: &iapyx_syntax::Parse| parsed.syntax().descendant(PORT_LIST).unwrap();
    let ports: Vec<_> = ast::PortList::cast(port_list(&parsed))
        .unwrap()
        .ports()
        .map(|port| ast::PortDecl::cast(port).unwrap())
        .collect();
    assert_eq!(ports.len(), 4);
    assert_eq!(
        ports
            .iter()
            .map(ast::PortDecl::direction)
            .collect::<Vec<_>>(),
        [Some("input"), None, Some("output"), None]
    );
    let names: Vec<_> = ports.iter().flat_map(ast::PortDecl::names).collect();
    assert_eq!(
        names
            .iter()
            .map(|item| item.name().unwrap())
            .collect::<Vec<_>>(),
        ["a", "b", "y", "z"]
    );
    assert_eq!(ports[2].net_type(), Some("reg"));
    assert_eq!(ports[2].range().unwrap().text(), "[7:0]");
    assert!(ports[1].range().is_none() && ports[3].range().is_none());

    // The same header read as IEEE 1800 has the same tree.
    let shared = "module m(input a, b, output y, z);\nendmodule\n";
    let verilog = ok(shared);
    let systemverilog = iapyx_syntax::parse_systemverilog(shared);
    assert!(systemverilog.is_ok(), "{}", systemverilog.render("t.sv"));
    assert_eq!(dump(&port_list(&verilog)), dump(&port_list(&systemverilog)));

    // A non-ANSI header keeps its bare ports (§12.3.2).
    let non_ansi = ok("module m(a, b, y);\n  input a, b;\n  output y;\nendmodule\n");
    let list = ast::PortList::cast(port_list(&non_ansi)).unwrap();
    assert_eq!(
        list.ports().map(|port| port.kind()).collect::<Vec<_>>(),
        [PORT, PORT, PORT]
    );
    assert_eq!(
        list.ports()
            .map(|port| port.text().to_string())
            .collect::<Vec<_>>(),
        ["a", "b", "y"]
    );
}

#[test]
fn non_ansi_header_ports_read_the_same_in_both_dialects() {
    let source = "module m(a, \\escaped , 5, .named(x), {c, d});\nendmodule\n";
    let port_list = |parsed: &iapyx_syntax::Parse| parsed.syntax().descendant(PORT_LIST).unwrap();
    let parsed = [parse(source), iapyx_syntax::parse_systemverilog(source)];
    for parsed in &parsed {
        let list = port_list(parsed);
        let ports: Vec<_> = ast::PortList::cast(list.clone())
            .unwrap()
            .ports()
            .map(|port| (port.kind(), port.text().to_string()))
            .collect();
        assert_eq!(
            ports,
            [
                (PORT, "a".to_string()),
                (PORT, "\\escaped".to_string()),
                (PORT, ".named(x)".to_string()),
                (PORT, "{c, d}".to_string()),
            ],
            "{}",
            parsed.render("t.v")
        );
        assert_eq!(list.child_node(ERROR).unwrap().text(), "5");
        let [diagnostic] = parsed.diagnostics() else {
            panic!("expected one diagnostic:\n{}", parsed.render("t.v"));
        };
        assert_eq!(diagnostic.message, "expected a port, found `5`");
        assert_eq!(diagnostic.range.start.as_usize(), source.find("5").unwrap());
        assert_eq!(parsed.syntax().text_at(diagnostic.range), "5");
        assert_eq!(parsed.syntax().text(), source);
    }
    assert_eq!(dump(&port_list(&parsed[0])), dump(&port_list(&parsed[1])));
}

#[test]
fn verilog_2005_port_initializers_follow_the_declaration() {
    for header in ["inout", "input", "output", "output wire"] {
        let source = format!("module m(output reg x = 0, {header} a, b = 1, {header} c = 2, output reg y = 3); endmodule");
        let parsed = parse(&source);
        assert_eq!(
            parsed.diagnostics().len(),
            2,
            "{header}: {}",
            parsed.render("t.v")
        );
        for (diagnostic, initializer) in parsed.diagnostics().iter().zip(["= 1", "= 2"]) {
            assert_eq!(
                diagnostic.range.start.as_usize(),
                source.find(initializer).unwrap()
            );
            assert_eq!(parsed.syntax().text_at(diagnostic.range), "=");
        }
        assert_eq!(parsed.syntax().text(), source);
    }

    for header in [
        "output reg",
        "output reg signed [3:0]",
        "output integer",
        "output time",
        "output logic",
    ] {
        let source = format!("module m({header} a, b = 1, {header} c = 2); endmodule");
        let parsed = ok(&source);
        let list = ast::PortList::cast(parsed.syntax().descendant(PORT_LIST).unwrap()).unwrap();
        let ports: Vec<_> = list
            .ports()
            .map(|p| ast::PortDecl::cast(p).unwrap())
            .collect();
        assert_eq!(ports.len(), 3);
        assert_eq!(ports[1].direction(), None);
        let items: Vec<_> = ports.iter().flat_map(ast::PortDecl::names).collect();
        assert!(items[0].value().is_none());
        assert_eq!(items[1].value().unwrap().text(), "1");
        assert_eq!(items[2].value().unwrap().text(), "2");
    }
}

#[test]
fn an_output_of_an_integer_or_a_time_type_in_a_body_is_read_as_verilog_2005() {
    // IEEE 1364-2005 A.2.1.2: `output output_variable_type
    // list_of_variable_port_identifiers ;`, with `output_variable_type ::=
    // integer | time` (A.2.2.1). Icarus Verilog 13.0 (`-g2005`) compiles it.
    // The type is one keyword with neither a signing nor a range, laid out
    // as IEEE 1800 lays it out.
    let source = concat!(
        "module m(a, y, z, t, u);\n",
        "  input a;\n",
        "  output integer y = -1, z;\n",
        "  output time t, u = 2;\n",
        "endmodule\n",
    );
    let verilog = ok(source);
    let module = |parsed: &iapyx_syntax::Parse| {
        ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap()
    };
    let items = |parsed: &iapyx_syntax::Parse| -> Vec<String> {
        module(parsed)
            .items()
            .map(|item| item.syntax().text().to_string())
            .collect()
    };
    assert_eq!(
        items(&verilog),
        [
            "input a;",
            "output integer y = -1, z;",
            "output time t, u = 2;"
        ]
    );
    let ports: Vec<_> = module(&verilog)
        .items()
        .filter_map(|item| match item {
            Item::Port(port) => Some(port),
            _ => None,
        })
        .collect();
    assert_eq!(ports[1].net_type(), None);
    assert_eq!(ports[1].range(), None);
    let integers = ports[1].names();
    assert_eq!(
        integers
            .iter()
            .map(|item| item.name().unwrap())
            .collect::<Vec<_>>(),
        ["y", "z"]
    );
    assert_eq!(integers[0].value().unwrap().text(), "-1");
    assert!(integers[1].value().is_none());
    let times = ports[2].names();
    assert!(times[0].value().is_none());
    assert_eq!(times[1].value().unwrap().text(), "2");
    let systemverilog = iapyx_syntax::parse_systemverilog(source);
    assert!(systemverilog.is_ok(), "{}", systemverilog.render("t.sv"));
    assert_eq!(dump(&verilog.syntax()), dump(&systemverilog.syntax()));

    // The type is an `output`'s alone, and takes neither a signing nor a
    // range: each is reported at the first token the standard does not allow.
    for (source, at) in [
        ("module m(y); input integer y; endmodule", "integer"),
        ("module m(y); inout time y; endmodule", "time"),
        ("module m(y); output integer [3:0] y; endmodule", "["),
        ("module m(y); output signed integer y; endmodule", "integer"),
    ] {
        let parsed = parse(source);
        assert!(!parsed.is_ok(), "{source}");
        let first = &parsed.diagnostics()[0];
        assert_eq!(parsed.syntax().text_at(first.range), at, "{source}");
    }
}

#[test]
fn verilog_2005_variable_output_lists_reject_invalid_declarators() {
    for (source, at) in [
        ("module m(a); output integer a [3:0]; endmodule", "[3:0]"),
        ("module m(a, b); output time a, b [3:0]; endmodule", "[3:0]"),
        (
            "module m(a); output integer (* keep = 1 *) a; endmodule",
            "(*",
        ),
        (
            "module m(a, b); output time a, (* keep = 1 *) b; endmodule",
            "(*",
        ),
        ("module m(a); output integer a,; endmodule", "; endmodule"),
    ] {
        let parsed = parse(source);
        assert!(!parsed.is_ok(), "{source}");
        let first = &parsed.diagnostics()[0];
        assert_eq!(
            first.range.start.as_usize(),
            source.find(at).unwrap(),
            "{source}"
        );
        assert_eq!(parsed.syntax().text(), source);
    }
}

#[test]
fn systemverilog_variable_output_names_keep_unpacked_dimensions() {
    let source = "module m(a, b, c); output integer a [3:0]; output time b, c [1:0]; endmodule";
    let parsed = iapyx_syntax::parse_systemverilog(source);
    assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));
    let module = ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let dimensions: Vec<_> = module
        .items()
        .filter_map(|item| match item {
            Item::Port(port) => Some(port),
            _ => None,
        })
        .flat_map(|port| port.names())
        .flat_map(|name| name.unpacked_dimensions())
        .map(|dimension| dimension.text().to_string())
        .collect();
    assert_eq!(dimensions, ["[3:0]", "[1:0]"]);
}

#[test]
fn a_trailing_declaration_comma_leaves_the_semicolon_for_its_caller() {
    fn check(language: Language, source: &str, names: &[&str]) -> SyntaxNode {
        let parsed = language.parse(source);
        let root = parsed.syntax();
        assert_eq!(root.text(), source);
        assert!(!root.contains_error_node(), "{}", dump(&root));

        // Only the semicolons after a trailing comma have a space before them.
        let expected: Vec<_> = source
            .match_indices(" ;")
            .map(|(at, _)| TextRange::at(at + 1, 1))
            .collect();
        let mut reported = Vec::new();
        for diagnostic in parsed.diagnostics() {
            assert_eq!(diagnostic.message, "expected a declaration name after `,`");
            reported.push(diagnostic.range);
        }
        assert_eq!(reported, expected, "{source}\n{}", parsed.render("t"));

        // No empty declaration item stands for the missing name.
        let items: Vec<_> = root.descendants().filter_map(ast::DeclItem::cast).collect();
        let read: Vec<_> = items.iter().map(|item| item.name().unwrap()).collect();
        assert_eq!(read, names, "{}", dump(&root));
        root
    }

    let sv = check(
        Language::SystemVerilog,
        "module t;
          int a, ;
          int b = 1, ;
          wire w, ;
          initial begin int c, ; c = 1; end
          initial for (int i = 0, ; i < 2; i++) a = i;
        endmodule",
        &["a", "b", "w", "c", "i"],
    );
    let values: Vec<_> = sv
        .descendants()
        .filter_map(ast::DeclItem::cast)
        .filter_map(|item| item.value())
        .collect();
    assert_eq!(
        values.iter().map(SyntaxNode::text).collect::<Vec<_>>(),
        ["1", "0"]
    );
    let loop_stmt = ast::ForStmt::cast(sv.descendant(FOR_STMT).unwrap()).unwrap();
    let spec = loop_stmt.spec().unwrap();
    assert_eq!(spec.child_node(EXPR).unwrap().text(), "i < 2");
    assert_eq!(spec.child_node(BLOCKING_ASSIGN).unwrap().text(), "i++");
    assert_eq!(loop_stmt.body().unwrap().text(), "a = i;");

    let v = check(
        Language::Verilog2005,
        "module t;
          reg a, ;
          wire w, ;
          integer i, ;
          initial begin : blk reg c, ; c = 1; end
        endmodule",
        &["a", "w", "i", "c"],
    );
    for root in [sv, v] {
        assert_eq!(root.descendant(BLOCKING_ASSIGN).unwrap().text(), "c = 1;");
    }

    check(
        Language::SystemVerilog,
        "module t; int a, b, /*missing*/ ; endmodule",
        &["a", "b"],
    );
    check(
        Language::SystemVerilog,
        "typedef struct packed { int a, ; bit b; } s_t;",
        &["a", "b"],
    );
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        check(
            language,
            "module t(a); input a, ; wire b; endmodule",
            &["a", "b"],
        );
    }
}

#[test]
fn items_of_a_module_body_and_their_parts() {
    let source = "\
module m;
  input [7:0] a;
  wire w1, w2;
  wire [3:0] v = 4'hF;
  trireg (small) #5 t;
  wand (strong0, weak1) w = x;
  reg signed [31:0] r = -1, mem [0:255];
  integer i = 0;
  real x;
  time t;
  event e;
  genvar g;
  parameter P = 1;
  localparam integer Q = 2;
  assign #1 y = a & b, z = c;
  defparam top.u.P = 1;
  counter #(.W(4), X) u0 (.clk(clk), .d(d), q), u1 (clk, d, q);
  and (supply0, strong1) #2 g1 (a, , c), g2 (y);
  always @(posedge clk) q <= d;
  initial #10 $display(\"hi\");
  generate
    if (P) begin : blk
      wire w;
    end else
      reg r;
    for (i = 0; i < 4; i = i + 1)
      begin : loop
        wire w;
      end
    case (P)
      1, 2: wire w;
      default: reg r;
    endcase
  endgenerate
  function automatic [7:0] f(input [3:0] a, b);
    reg c;
    f = a + b;
  endfunction
  task t(output x);
    input y;
    x = y;
  endtask
  specify
    specparam tRise = 1:2:3;
    (a => b) = (1, 2, 3);
    (a, b *> c, d) = (1:2:3, 4:5:6, 7:8:9);
    (posedge clk => (q : d)) = 1;
    if (a) (a +=> b) = 1;
    ifnone (a => b) = 1;
    $setup(a, posedge clk, 1);
  endspecify
  (* keep *) wire k;
  `MACRO(x)
endmodule";
    let parse = ok(source);
    let module = ast::ModuleDecl::cast(parse.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let items: Vec<Item> = module.items().collect();
    let kinds: Vec<SyntaxKind> = items.iter().map(|item| item.kind()).collect();
    assert_eq!(
        kinds,
        vec![
            PORT_DECL,
            NET_DECL,
            NET_DECL,
            NET_DECL,
            NET_DECL,
            VAR_DECL,
            VAR_DECL,
            VAR_DECL,
            VAR_DECL,
            EVENT_DECL,
            GENVAR_DECL,
            PARAM_DECL,
            PARAM_DECL,
            CONT_ASSIGN,
            DEFPARAM,
            INSTANTIATION,
            INSTANTIATION,
            ALWAYS,
            INITIAL,
            GENERATE_REGION,
            FUNCTION_DECL,
            TASK_DECL,
            SPECIFY_BLOCK,
            NET_DECL,
            MACRO_ITEM
        ]
    );
    let Item::Net(trireg) = &items[3] else {
        panic!("a trireg")
    };
    assert_eq!(trireg.net_type(), Some("trireg"));
    assert_eq!(trireg.charge_strength().unwrap().text(), "(small)");
    assert_eq!(trireg.delay().unwrap().values().count(), 1);
    let Item::Net(wand) = &items[4] else {
        panic!("a wand")
    };
    assert_eq!(wand.drive_strength().unwrap().text(), "(strong0, weak1)");
    let Item::Var(reg) = &items[5] else {
        panic!("a reg")
    };
    assert!(reg.is_signed());
    let names = reg.names();
    assert_eq!(names.len(), 2);
    assert_eq!(names[0].name(), Some("r"));
    assert_eq!(names[0].value().unwrap().text(), "-1");
    assert_eq!(names[1].select().unwrap().text(), "[0:255]");
    let ranges: Vec<_> = names[1]
        .unpacked_dimensions()
        .map(|range| range.text().to_string())
        .collect();
    assert_eq!(ranges, ["[0:255]"]);
    assert_eq!(names[0].unpacked_dimensions().count(), 0);
    let Item::Param(local) = &items[12] else {
        panic!("a localparam")
    };
    assert_eq!(local.keyword(), Some("localparam"));
    assert_eq!(local.param_type(), Some("integer"));
    let Item::Assign(assign) = &items[13] else {
        panic!("an assign")
    };
    assert_eq!(assign.assignments().count(), 2);
    let Item::Instantiation(counter) = &items[15] else {
        panic!("a counter")
    };
    assert!(!counter.is_gate());
    assert_eq!(counter.target(), Some("counter"));
    let instances: Vec<_> = counter.instances().collect();
    assert_eq!(instances.len(), 2);
    assert_eq!(instances[0].name(), Some("u0"));
    let connections: Vec<_> = instances[0].connections().unwrap().connections().collect();
    assert_eq!(connections.len(), 3);
    assert!(connections[0].is_named());
    assert_eq!(connections[0].name(), Some("clk"));
    assert_eq!(connections[0].expr().unwrap().text(), "clk");
    assert!(!connections[2].is_named());
    assert_eq!(connections[2].expr().unwrap().text(), "q");
    let Item::Instantiation(gate) = &items[16] else {
        panic!("a gate")
    };
    assert!(gate.is_gate());
    assert_eq!(gate.target(), Some("and"));
    assert_eq!(gate.instances().count(), 2);
    let Item::Process(process) = &items[17] else {
        panic!("an always")
    };
    let always = ast::Always::cast(process.clone()).unwrap();
    let statement = always.statement().unwrap();
    let StmtKind::Nonblocking(assign) = statement.kind() else {
        panic!("a nonblocking assignment")
    };
    assert_eq!(assign.lvalue().unwrap().text(), "q");
    assert_eq!(assign.value().unwrap().text(), "d");
    assert!(always.sensitivity().is_some());
    let Item::Generate(region) = &items[19] else {
        panic!("a generate region")
    };
    let generated: Vec<_> = region.items().collect();
    assert_eq!(generated.len(), 3);
    let ast::GenerateKind::If(cond) = generated[0].kind() else {
        panic!("an if")
    };
    assert_eq!(cond.condition().unwrap().text(), "P");
    assert!(cond.then_item().is_some() && cond.else_item().is_some());
    let Item::Function(function) = &items[20] else {
        panic!("a function")
    };
    assert!(function.is_automatic());
    assert_eq!(function.name(), Some("f"));
    assert_eq!(function.ports().count(), 2);
    assert_eq!(function.statements().count(), 1);
    let Item::Task(task) = &items[21] else {
        panic!("a task")
    };
    // The body declares `y` beside the list of the header, which is an item
    // of the body and no port of the task.
    let ports: Vec<_> = task.ports().collect();
    assert_eq!(ports.len(), 1);
    assert_eq!(ports[0].name(), Some("x"));
    assert_eq!(task.items().count(), 1);
    let Item::Specify(specify) = &items[22] else {
        panic!("a specify block")
    };
    let specified: Vec<_> = specify.items().collect();
    assert_eq!(specified.len(), 7);
    assert!(matches!(
        specified[0].kind(),
        ast::SpecifyKind::Specparam(_)
    ));
    for item in &specified[1..6] {
        assert!(matches!(item.kind(), ast::SpecifyKind::Path(_)), "{item:?}");
    }
    assert!(matches!(specified[6].kind(), ast::SpecifyKind::Check(_)));
    let attributes = parse.syntax().descendant(ATTRIBUTE).unwrap();
    assert_eq!(attributes.text(), "(* keep *)");
    assert_eq!(parse.syntax().descendant(MACRO_ARGS).unwrap().text(), "(x)");
}

/// `text` in the body of a module of Verilog-2005, directly and inside a
/// generate region. The keywords of the region stand on lines the direct
/// form leaves empty, so a position is the same in both.
fn directly_and_in_a_region(text: &str) -> [String; 2] {
    [["", ""], ["generate", "endgenerate"]].map(|[open, close]| {
        format!("module m;\n  genvar i, j;\n{open}\n{text}\n{close}\n  wire last;\nendmodule\n")
    })
}

#[test]
fn a_generate_construct_directly_in_a_body_of_verilog_2005_is_read_as_in_a_region() {
    // IEEE 1364-2005 A.1.4: `module_or_generate_item` derives the loop and
    // the conditional generate constructs, each after its attribute
    // instances, and §12.4 makes the region around them optional.
    for (text, kind) in [
        ("  if (1) begin : g wire w; end", GENERATE_IF),
        (
            "  if (1) begin wire w; end else begin : h wire v; end",
            GENERATE_IF,
        ),
        (
            "  if (0) wire w; else if (1) wire v; else wire u;",
            GENERATE_IF,
        ),
        ("  (* keep *) if (1) begin : g wire w; end", GENERATE_IF),
        ("  case (1) 1: begin : g wire w; end endcase", GENERATE_CASE),
        (
            "  case (1) 0, 2: wire w; default: wire v; endcase",
            GENERATE_CASE,
        ),
        ("  (* keep *) case (1) 1: wire w; endcase", GENERATE_CASE),
        (
            "  for (i = 0; i < 2; i = i + 1) begin : g wire w; end",
            GENERATE_FOR,
        ),
        ("  for (i = 0; i < 2; i = i + 1) wire w;", GENERATE_FOR),
        (
            concat!(
                "  (* keep *) for (i = 0; i < 2; i = i + 1) begin : g\n",
                "    for (j = 0; j < 2; j = j + 1) begin : h\n",
                "      if (i == j) begin : s wire w; end\n",
                "    end\n",
                "  end",
            ),
            GENERATE_FOR,
        ),
    ] {
        let [direct, region] = directly_and_in_a_region(text).map(|source| {
            let parse = ok(&source);
            assert_eq!(
                parse.syntax().text(),
                source,
                "the tree does not round-trip"
            );
            parse
        });
        let module = ast::ModuleDecl::cast(direct.syntax().child_node(MODULE_DECL).unwrap());
        let items: Vec<SyntaxKind> = module.unwrap().items().map(|item| item.kind()).collect();
        assert_eq!(items, [GENVAR_DECL, kind, NET_DECL], "{text}");
        let [direct, region] = [direct, region].map(|parse| -> Vec<(SyntaxKind, String)> {
            parse
                .syntax()
                .descendant(kind)
                .unwrap()
                .descendants()
                .map(|node| (node.kind(), node.text().to_string()))
                .collect()
        });
        assert_eq!(direct, region, "{text}");
    }
}

#[test]
fn what_a_generate_region_of_verilog_2005_refuses_is_refused_directly_in_a_body() {
    // A.4.2 takes `case` alone, one item for a branch and one plain
    // assignment for the step.
    for (text, column, message) in [
        (
            "  casez (1) 1: wire w; default: wire v; endcase",
            3,
            "expected `case`, found `casez`",
        ),
        (
            "  casex (1) 1: wire w; endcase",
            3,
            "expected `case`, found `casex`",
        ),
        ("  if (1) last = 1;", 15, "expected a name"),
        (
            "  for (i = 0; i < 2; i++) wire w;",
            23,
            "expected `=`, found `+`",
        ),
    ] {
        for source in directly_and_in_a_region(text) {
            let parse = parse(&source);
            assert_eq!(
                parse.render("test.v"),
                format!("test.v:4:{column}: error: {message}\n"),
                "{source}"
            );
            assert_eq!(parse.syntax().text(), source);
            let module = parse.syntax().child_node(MODULE_DECL).unwrap();
            let module = ast::ModuleDecl::cast(module).unwrap();
            assert_eq!(module.items().last().unwrap().kind(), NET_DECL, "{source}");
        }
    }
}

#[test]
fn expressions_follow_the_precedence_of_the_standard() {
    let source = "module m; assign a = b ? c + d * e : f ** g ** h && i | j ^ k & l == m < n << o[3:0] >>> p, q = {r, {2{s}}}, t = -(u[1]), v = $signed(w) % x[base+:4]; endmodule";
    let parse = ok(source);
    let assigns: Vec<SyntaxNode> = parse
        .syntax()
        .descendant(CONT_ASSIGN)
        .unwrap()
        .child_nodes(NET_ASSIGN)
        .collect();
    assert_eq!(assigns.len(), 4);
    // The first assignment: every operator nests by precedence.
    let first = assigns[0].clone();
    let conditional = first.descendant(CONDITIONAL_EXPR).unwrap();
    assert_eq!(
        conditional.text(),
        "b ? c + d * e : f ** g ** h && i | j ^ k & l == m < n << o[3:0] >>> p"
    );
    let binary = |node: &SyntaxNode, op: &str| {
        node.descendants()
            .find(|n| {
                n.kind() == BINARY_EXPR
                    && ast::BinaryExpr::cast(n.clone()).unwrap().op() == Some(op)
            })
            .unwrap()
    };
    let times = binary(&conditional, "*");
    assert_eq!(times.text(), "d * e");
    let power = binary(&conditional, "**");
    // `**` binds tighter than `&&` and looser than nothing else here.
    assert_eq!(power.text(), "f ** g ** h");
    let and = binary(&conditional, "&&");
    assert_eq!(and.lhs_text(), "f ** g ** h");
    // `|` binds tighter than `&&`, and looser than `^`.
    let pipe = binary(&conditional, "|");
    assert_eq!(pipe.text(), "i | j ^ k & l == m < n << o[3:0] >>> p");
    let xor = binary(&conditional, "^");
    assert_eq!(xor.text(), "j ^ k & l == m < n << o[3:0] >>> p");
    let amp = binary(&conditional, "&");
    assert_eq!(amp.text(), "k & l == m < n << o[3:0] >>> p");
    let eq = binary(&conditional, "==");
    assert_eq!(eq.text(), "l == m < n << o[3:0] >>> p");
    let lt = binary(&conditional, "<");
    assert_eq!(lt.text(), "m < n << o[3:0] >>> p");
    // Shifts share a precedence and associate to the left.
    let shl = binary(&conditional, "<<");
    assert_eq!(shl.text(), "n << o[3:0]");
    let ashr = binary(&conditional, ">>>");
    assert_eq!(ashr.text(), "n << o[3:0] >>> p");
    // Concatenation, replication, calls and part selects.
    let concat = assigns[1].descendant(CONCAT).unwrap();
    assert_eq!(concat.text(), "{r, {2{s}}}");
    let replication = assigns[1].descendant(REPLICATION).unwrap();
    assert_eq!(replication.text(), "{2{s}}");
    assert_eq!(
        ast::Replication::cast(replication)
            .unwrap()
            .count()
            .unwrap()
            .text(),
        "2"
    );
    let unary = assigns[2].descendant(UNARY_EXPR).unwrap();
    assert_eq!(unary.text(), "-(u[1])");
    let call = ast::Call::cast(assigns[3].descendant(CALL).unwrap()).unwrap();
    assert_eq!(call.callee().unwrap().text(), "$signed");
    assert!(call.callee().unwrap().is_system());
    assert_eq!(call.args().unwrap().exprs().count(), 1);
    let select = assigns[3]
        .descendants()
        .find(|n| n.kind() == SELECT && n.text().contains("+:"))
        .unwrap();
    assert_eq!(select.text(), "[base+:4]");
}

trait LhsText {
    fn lhs_text(&self) -> String;
}

impl LhsText for SyntaxNode {
    fn lhs_text(&self) -> String {
        ast::BinaryExpr::cast(self.clone())
            .unwrap()
            .lhs()
            .unwrap()
            .text()
            .to_string()
    }
}

#[test]
fn statements_of_every_kind_read_through_the_typed_view() {
    let source = "\
module m;
  initial begin : name
    integer i;
    a = 1; b <= c; d = #1 e; f <= @(posedge clk) g; h = repeat (2) @* i;
    assign j = 1; deassign j; force k = 0; release k;
    if (a) x = 1; else if (b) y = 2; else z = 3;
    casez (a) 1, 2: p = 1; default: q = 2; endcase
    casex (a) default q = 2; endcase
    for (i = 0; i < 10; i = i + 1) r = i;
    for (; a; ) ;
    while (a) s = 1;
    repeat (3) t = 1;
    forever u = 1;
    wait (a) v = 1;
    disable blk;
    -> ev;
    #5 w = 1;
    @(*) x = 1;
    @(a or b, posedge c) y = 1;
    my_task(1, 2);
    $finish(0);
    ;
    `MACRO
    fork : par
      a = 1;
    join
  end
endmodule";
    let parse = ok(source);
    let block = ast::SeqBlock::cast(parse.syntax().descendant(SEQ_BLOCK).unwrap()).unwrap();
    assert_eq!(block.name(), Some("name"));
    assert_eq!(block.items().count(), 1);
    let statements: Vec<Stmt> = block.statements().collect();
    let shapes: Vec<&str> = statements
        .iter()
        .map(|stmt| match stmt.kind() {
            StmtKind::Null => "null",
            StmtKind::Unclassified => "unclassified",
            StmtKind::Seq(_) => "seq",
            StmtKind::Par(_) => "par",
            StmtKind::If(_) => "if",
            StmtKind::Case(_) => "case",
            StmtKind::For(_) => "for",
            StmtKind::While(_) => "while",
            StmtKind::Repeat(_) => "repeat",
            StmtKind::Forever(_) => "forever",
            StmtKind::Delay(..) => "delay",
            StmtKind::Event(..) => "event",
            StmtKind::Wait(_) => "wait",
            StmtKind::WaitOrder(_) => "wait-order",
            StmtKind::Disable(_) => "disable",
            StmtKind::Trigger(_) => "trigger",
            StmtKind::ProcdAssign(_) => "procd",
            StmtKind::Blocking(_) => "blocking",
            StmtKind::Nonblocking(_) => "nonblocking",
            StmtKind::Task(_) => "task",
            StmtKind::CheckerInstantiation(_) => "checker",
            StmtKind::Macro(_) => "macro",
            // The statements of IEEE 1800, which tests/systemverilog.rs
            // reads through this view; none is in this block.
            StmtKind::DoWhile(_) => "do-while",
            StmtKind::Foreach(_) => "foreach",
            StmtKind::Break => "break",
            StmtKind::Continue => "continue",
            StmtKind::Return(_) => "return",
            StmtKind::Expr(_) => "expression",
            StmtKind::IncDec(_) => "increment",
            StmtKind::Assertion(_) => "assertion",
            StmtKind::Immediate(_) => "immediate",
            StmtKind::Randcase(_) => "randcase",
            StmtKind::Randsequence(_) => "randsequence",
            StmtKind::ClockingBlock(_) => "clocking",
            StmtKind::Cycle(..) => "cycle",
        })
        .collect();
    assert_eq!(
        shapes,
        vec![
            "blocking",
            "nonblocking",
            "blocking",
            "nonblocking",
            "blocking",
            "procd",
            "procd",
            "procd",
            "procd",
            "if",
            "case",
            "case",
            "for",
            "for",
            "while",
            "repeat",
            "forever",
            "wait",
            "disable",
            "trigger",
            "delay",
            "event",
            "event",
            "task",
            "task",
            "null",
            "macro",
            "par"
        ]
    );
    let StmtKind::Blocking(assign) = statements[2].kind() else {
        panic!()
    };
    assert_eq!(assign.control().unwrap().text(), "#1");
    let StmtKind::Blocking(assign) = statements[4].kind() else {
        panic!()
    };
    assert_eq!(assign.control().unwrap().text(), "repeat (2) @*");
    let StmtKind::If(then_if) = statements[9].kind() else {
        panic!()
    };
    assert_eq!(then_if.condition().unwrap().text(), "a");
    let else_if = match then_if.else_branch().unwrap().kind() {
        StmtKind::If(inner) => inner.clone(),
        _ => panic!("else if"),
    };
    assert_eq!(else_if.condition().unwrap().text(), "b");
    let StmtKind::Case(case) = statements[10].kind() else {
        panic!()
    };
    assert_eq!(case.keyword(), Some("casez"));
    let arms: Vec<_> = case.arms().collect();
    assert_eq!(arms.len(), 2);
    let item = ast::CaseItem::cast(arms[0].clone()).unwrap();
    assert_eq!(item.patterns().count(), 2);
    let StmtKind::For(first_for) = statements[12].kind() else {
        panic!()
    };
    assert_eq!(first_for.spec().unwrap().text(), "i = 0; i < 10; i = i + 1");
    let StmtKind::Delay(control, _) = statements[20].kind() else {
        panic!()
    };
    assert_eq!(control.text(), "#5");
    let StmtKind::Event(control, _) = statements[21].kind() else {
        panic!()
    };
    assert!(control.is_implicit());
    let StmtKind::Event(control, _) = statements[22].kind() else {
        panic!()
    };
    let edges: Vec<String> = control
        .expression()
        .unwrap()
        .items()
        .map(|item| match (item.edge, item.cond) {
            (None, None) => item.expr.text().to_owned(),
            (edge, None) => format!("{} {}", edge.unwrap_or_default(), item.expr.text()),
            (None, Some(cond)) => format!("{} iff {}", item.expr.text(), cond.text()),
            (Some(edge), Some(cond)) => {
                format!("{edge} {} iff {}", item.expr.text(), cond.text())
            }
        })
        .collect();
    assert_eq!(edges, ["a", "b", "posedge c"]);
    let StmtKind::Task(task) = statements[23].kind() else {
        panic!()
    };
    assert_eq!(task.call().unwrap().args().unwrap().exprs().count(), 2);
    let StmtKind::Task(task) = statements[24].kind() else {
        panic!()
    };
    assert!(task.call().unwrap().callee().unwrap().is_system());
    let par = ast::ParBlock::cast(parse.syntax().descendant(PAR_BLOCK).unwrap()).unwrap();
    assert_eq!(par.name(), Some("par"));
    assert_eq!(par.statements().count(), 1);
}

/// Each branch of an `if` is a statement or a null statement (IEEE
/// 1364-2005 §9.4, Annex A.6.6): a lone `;` holds its position, so the
/// statement after `else` is the else branch, and a branch that is not
/// written is not a null statement.
#[test]
fn a_null_branch_of_an_if_holds_its_position() {
    let shape = |branch: Option<Stmt>| match branch {
        None => "absent".to_owned(),
        Some(branch) => match branch.kind() {
            StmtKind::Null => format!("null `{}`", branch.syntax().text()),
            StmtKind::If(_) => "if".to_owned(),
            _ => branch.syntax().text().to_owned(),
        },
    };
    for (written, then_branch, else_branch) in [
        ("if (c) ; else f = 9;", "null `;`", "f = 9;"),
        ("if (c) f = 9; else ;", "f = 9;", "null `;`"),
        ("if (c) ;", "null `;`", "absent"),
        ("if (c) f = 9;", "f = 9;", "absent"),
        ("if (c) ; else ;", "null `;`", "null `;`"),
        ("if (c) begin end else f = 9;", "begin end", "f = 9;"),
        (
            "if (c) (* keep *) ; else f = 9;",
            "null `(* keep *) ;`",
            "f = 9;",
        ),
        ("if (a) if (b) ; else f = 9;", "if", "absent"),
    ] {
        let source = format!("module m; initial {written} endmodule");
        let parse = ok(&source);
        let conditional = ast::IfStmt::cast(parse.syntax().descendant(IF_STMT).unwrap()).unwrap();
        assert_eq!(shape(conditional.then_branch()), then_branch, "{written}");
        assert_eq!(shape(conditional.else_branch()), else_branch, "{written}");
    }
    // The `else` belongs to the nearest `if`, whose first branch is the `;`.
    let parse = ok("module m; initial if (a) if (b) ; else f = 9; endmodule");
    let inner = parse
        .syntax()
        .descendants()
        .filter_map(ast::IfStmt::cast)
        .nth(1)
        .unwrap();
    assert_eq!(inner.condition().unwrap().text(), "b");
    assert_eq!(shape(inner.then_branch()), "null `;`");
    assert_eq!(shape(inner.else_branch()), "f = 9;");
}

#[test]
fn primitives_configurations_and_delays() {
    let udp = "\
primitive udp1 (output reg q, input a, input b);
  initial q = 1'b0;
  table
    0 0 : ? : - ;
    1 ? : 0 : 1 ;
    (01) 1 : 1 : x ;
  endtable
endprimitive";
    let parse = ok(udp);
    let primitive = ast::UdpDecl::cast(parse.syntax().child_node(UDP_DECL).unwrap()).unwrap();
    assert_eq!(primitive.name(), Some("udp1"));
    assert_eq!(primitive.ports().count(), 3);
    assert!(primitive.initial().is_some());
    let entries: Vec<_> = primitive.entries().collect();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[2].groups().count(), 3);
    assert_eq!(entries[2].groups().next().unwrap().text(), "(01) 1");
    assert_eq!(entries[2].groups().nth(2).unwrap().text(), "x");

    let config = "\
config cfg;
  design lib1.top1, top2;
  default liblist lib1 lib2;
  instance top.u1 liblist lib1;
  instance top.u2 use lib2.cell2;
  cell lib1.cell1 liblist lib1;
  cell cell3 use lib3.cell4:config;
endconfig";
    let parse = ok(config);
    let config = ast::ConfigDecl::cast(parse.syntax().child_node(CONFIG_DECL).unwrap()).unwrap();
    assert_eq!(config.name(), Some("cfg"));
    assert_eq!(config.clauses().count(), 6);

    let delays = "module m; wire #5 w; wire #(1) x; wire #(1, 2) y; wire #(1:2:3, 4, 5:6:7) z; and #(1,2) g (a, b, c); endmodule";
    let parse = ok(delays);
    let delays: Vec<_> = parse
        .syntax()
        .descendants()
        .filter(|n| n.kind() == DELAY)
        .collect();
    assert_eq!(
        delays.iter().map(|d| d.text()).collect::<Vec<_>>(),
        ["#5", "#(1)", "#(1, 2)", "#(1:2:3, 4, 5:6:7)", "#(1,2)"]
    );
    assert_eq!(
        ast::Delay::cast(delays[3].clone())
            .unwrap()
            .values()
            .count(),
        3
    );
    assert_eq!(delays[3].descendant(MIN_TYP_MAX).unwrap().text(), "1:2:3");
}

/// A branch of a generate `if` and an item of a generate `case` may be a
/// lone `;` (IEEE 1364-2005 A.4.2 `generate_block_or_null`). Each is a
/// generate item that holds the `;` and nothing else, so the branch is there
/// and is empty.
#[test]
fn a_null_generate_block_is_a_branch_of_a_conditional_in_verilog_2005() {
    for (construct, nulls) in [
        ("if (1) ;", 1),
        ("if (1) ; else ;", 2),
        ("if (1) ; else begin : g wire w; end", 1),
        ("if (0) begin : g wire w; end else ;", 1),
        ("if (1) if (0) ; else begin : g wire w; end", 1),
        ("case (1) 0: begin : g wire w; end default: ; endcase", 1),
        ("case (1) 0: begin : g wire w; end default ; endcase", 1),
        ("case (1) 1: ; default: begin : g wire w; end endcase", 1),
        ("case (1) 0, 1: ; default: ; endcase", 2),
    ] {
        let source =
            format!("module m;\ngenerate\n{construct}\nwire after;\nendgenerate\nendmodule");
        let parsed = ok(&source);
        assert_eq!(parsed.syntax().text(), source);
        let region =
            ast::GenerateRegion::cast(parsed.syntax().descendant(GENERATE_REGION).unwrap());
        assert_eq!(region.unwrap().items().count(), 2, "{construct}");
        let found = parsed
            .syntax()
            .descendants()
            .filter(|node| matches!(node.kind(), GENERATE_IF | CASE_ITEM | CASE_DEFAULT))
            .flat_map(|node| node.child_nodes(GENERATE_ITEM).collect::<Vec<_>>())
            .filter(|item| item.text() == ";")
            .count();
        assert_eq!(found, nulls, "{construct}");
    }

    // The `else` belongs to the inner `if`, whose first branch is the null
    // one.
    let parsed = ok("module m; generate if (1) if (0) ; else wire w; endgenerate endmodule");
    let outer = ast::GenerateIf::cast(parsed.syntax().descendant(GENERATE_IF).unwrap()).unwrap();
    assert!(outer.else_item().is_none());
    let ast::GenerateKind::If(inner) = outer.then_item().unwrap().kind() else {
        panic!("the branch is the inner `if`")
    };
    assert_eq!(inner.then_item().unwrap().syntax().text(), ";");
    assert_eq!(inner.else_item().unwrap().syntax().text(), "wire w;");
}

/// Only the branches of a conditional take the null block (IEEE 1364-2005
/// A.4.2): a loop takes a `generate_block`, and a `;` among the items of a
/// module, a region or a block is none of its items. Both references read
/// most of these, so no comparison with them pins the rule.
#[test]
fn a_lone_semicolon_is_no_other_generate_item_in_verilog_2005() {
    // Each with `@` before the `;` that is reported.
    for marked in [
        "generate for (i = 0; i < 2; i = i + 1) @; endgenerate",
        "generate if (1) ; @; endgenerate",
        "generate if (1) ; else ; @; endgenerate",
        "generate case (1) 1: ; @; endcase endgenerate",
        "generate if (1) begin : g @; end endgenerate",
        "generate if (1) (* keep *) @; endgenerate",
        "generate @; endgenerate",
        "generate wire a; @; endgenerate",
        "wire a;@;",
        "@;",
    ] {
        let marked = format!("module m;\ngenvar i;\n{marked}\nendmodule");
        let (line, column) = position(&marked, "@");
        let source = marked.replace('@', "");
        let parsed = parse(&source);
        assert_eq!(parsed.syntax().text(), source);
        let rendered = parsed.render("test.v");
        assert_eq!(parsed.diagnostics().len(), 1, "{source}\n{rendered}");
        assert!(
            rendered.starts_with(&format!("test.v:{line}:{column}: error: expected a "))
                && rendered.contains(" item, found `;`"),
            "{source}\n{rendered}"
        );
    }
}

#[test]
fn errors_are_reported_for_each_bad_construct_with_line_and_column() {
    let source = "\
module m;
  wire [7:0 a;
  reg b
  assign c = ;
  wire d;
  always @ begin x = 1; end
endmodule";
    let parse = parse(source);
    let diagnostics = parse.diagnostics();
    assert_eq!(diagnostics.len(), 4, "{}", parse.render("m.v"));
    let rendered = parse.render("m.v");
    let lines: Vec<&str> = rendered.lines().collect();
    // A missing `;` is reported at the token that follows it.
    for (index, needle) in ["a;", "assign c", "= ;", "begin"].iter().enumerate() {
        let (line, column) = position(source, needle);
        let column = column + if *needle == "= ;" { 2 } else { 0 };
        assert!(
            lines[index].starts_with(&format!("m.v:{line}:{column}: error: ")),
            "{rendered}"
        );
    }
    assert_eq!(parse.syntax().text(), source);
    // The good items are still parsed whole.
    let module = ast::ModuleDecl::cast(parse.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let items: Vec<Item> = module.items().collect();
    assert!(items
        .iter()
        .any(|item| matches!(item, Item::Net(n) if n.names()[0].name() == Some("d"))));
    assert!(items
        .iter()
        .any(|item| matches!(item, Item::Process(node) if node.kind() == ALWAYS)));
    // A diagnostic points at the caret of the offending text.
    let with_caret = diagnostics[2].render_with_caret("m.v", source, parse.line_index());
    assert!(
        with_caret.ends_with("  assign c = ;\n             ^"),
        "{with_caret}"
    );
}

#[test]
fn recovery_continues_past_bad_constructs_at_every_level() {
    let cases: [(&str, Vec<&str>); 8] = [
        (
            "module m; endmodule\nwire w;\nmodule n; endmodule",
            vec!["wire"],
        ),
        ("module m; reg ; wire w; endmodule", vec!["; wire"]),
        (
            "module m; initial begin x = ; y = 1; end endmodule",
            vec!["; y"],
        ),
        (
            "module m; initial begin if ( x = 1; end endmodule",
            vec!["= 1;"],
        ),
        (
            "module m; function f; input ; endfunction endmodule",
            vec!["; endfunction"],
        ),
        (
            "module m; specify (a => ) = 1; endspecify endmodule",
            vec![") ="],
        ),
        ("garbage\nmodule m; endmodule", vec!["garbage"]),
        (
            "module m; wire w; wire x; assign y = ; endmodule",
            vec!["; endmodule"],
        ),
    ];
    for (source, needles) in cases {
        let parse = parse(source);
        let expected: Vec<(u32, u32)> = needles.iter().map(|n| position(source, n)).collect();
        let spans: Vec<(u32, u32)> = parse
            .diagnostics()
            .iter()
            .map(|d| {
                let span = parse.line_index().span(source, d.range.start);
                (span.line, span.column)
            })
            .collect();
        assert_eq!(spans, expected, "{source}\n{}", parse.render("t.v"));
        assert_eq!(parse.syntax().text(), source);
        assert!(!parse.is_ok());
    }
    // A missing `endmodule` is reported at the end of the file.
    let parsed = parse("module m; wire w;");
    assert_eq!(
        parsed.render("t.v"),
        "t.v:1:18: error: expected `endmodule`, found the end of the file\n"
    );
}

/// The one-based line and column of every diagnostic, in order.
fn reported_positions(parse: &iapyx_syntax::Parse, source: &str) -> Vec<(u32, u32)> {
    parse
        .diagnostics()
        .iter()
        .map(|diagnostic| {
            let span = parse.line_index().span(source, diagnostic.range.start);
            (span.line, span.column)
        })
        .collect()
}

#[test]
fn a_partly_read_item_is_reported_once_at_the_token_it_stopped_at() {
    // An item that read symbols before a token it cannot read reports
    // that token and leaves it in place. The loop offers the token once
    // more, and nothing reports it again, in every loop that recovers with
    // `recover_stuck`. Each pair differs only in the white space before
    // the offending token, which the next item's node emits before it
    // reads anything.
    let cases: [(&str, &str, &str, &str, SyntaxKind, SyntaxKind); 6] = [
        (
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1 +\n  endtable\nendprimitive\n",
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1+\n  endtable\nendprimitive\n",
            "+",
            "expected a table symbol, found `+`",
            UDP_TABLE,
            KW_endtable,
        ),
        (
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1 wire\n  endtable\nendprimitive\n",
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1wire\n  endtable\nendprimitive\n",
            "wire",
            "expected a table symbol, found `wire`",
            UDP_TABLE,
            KW_endtable,
        ),
        (
            "config c;\n  design + ;\nendconfig\n",
            "config c;\n  design+ ;\nendconfig\n",
            "+",
            "expected `;`, found `+`",
            CONFIG_DECL,
            KW_endconfig,
        ),
        (
            "module m;\n  specify\n    (a => b) = 1 wire\n  endspecify\nendmodule\n",
            "module m;\n  specify\n    (a => b) = 1wire\n  endspecify\nendmodule\n",
            "wire",
            "expected `;`, found `wire`",
            SPECIFY_BLOCK,
            KW_endspecify,
        ),
        (
            "module m;\n  generate\n    wire w + ;\n  endgenerate\nendmodule\n",
            "module m;\n  generate\n    wire w+ ;\n  endgenerate\nendmodule\n",
            "+",
            "expected `;`, found `+`",
            GENERATE_REGION,
            KW_endgenerate,
        ),
        (
            "module m;\n  generate\n    begin : b\n      wire w + ;\n    end\n  endgenerate\nendmodule\n",
            "module m;\n  generate\n    begin : b\n      wire w+ ;\n    end\n  endgenerate\nendmodule\n",
            "+",
            "expected `;`, found `+`",
            GENERATE_BLOCK,
            KW_end,
        ),
    ];
    for (spaced, tight, offending, message, construct, closer) in cases {
        for source in [spaced, tight] {
            let parse = parse(source);
            let rendered = parse.render("t.v");
            let diagnostics = parse.diagnostics();
            assert_eq!(diagnostics.len(), 1, "{source}\n{rendered}");
            assert_eq!(diagnostics[0].message, message, "{source}");
            assert_eq!(
                reported_positions(&parse, source),
                [position(source, offending)],
                "{source}\n{rendered}"
            );
            // The keyword that closes the construct still closes it.
            let node = parse.syntax().descendant(construct).unwrap();
            assert!(
                closes_with(&node, closer),
                "{source}\n{}",
                dump(&parse.syntax())
            );
            assert_eq!(parse.syntax().text(), source);
        }
    }
}

#[test]
fn an_item_that_starts_at_a_reported_token_keeps_its_own_diagnostics() {
    // The token an item reported and stopped at may start the next item
    // when the loop offers it again; that item is a construct of its own.
    let source = "module m;\n  generate\n    wire w input x\n  endgenerate\nendmodule\n";
    let parse = parse(source);
    let rendered = parse.render("t.v");
    assert_eq!(
        reported_positions(&parse, source),
        [position(source, "input"), position(source, "endgenerate")],
        "{rendered}"
    );
    let port = parse.syntax().descendant(PORT_DECL).unwrap();
    assert_eq!(port.text(), "input x", "{}", dump(&parse.syntax()));
    assert_eq!(parse.syntax().text(), source);
}

/// A row of the table of a partly read item of a loop over items or
/// statements: the source with white space before the offending token and
/// the same source without it, the diagnostic the token receives, the
/// construct the recovery still closes and the token that closes it, and
/// the tokens reported, the offending one first.
struct PartlyReadItem {
    spaced: &'static str,
    tight: &'static str,
    message: &'static str,
    construct: SyntaxKind,
    closer: SyntaxKind,
    reported: &'static [&'static str],
}

#[test]
fn a_verification_item_stopped_at_the_token_it_reported_is_reported_once_there() {
    // An item of a loop of the verification half may read symbols before
    // a token it cannot read, report that token and leave it in place.
    // The loop offers the token once more, and nothing reports it again.
    // Each row is a loop of `verification.rs` that can do so, and the pair
    // of a row differs only in the white space before the offending
    // token. The tokens the recovery reports after the offending one are
    // each at a token of their own. A loop that stops at the offending
    // token leaves its closer to the recovery around it, so the construct
    // checked is the one the recovery still closes, the loop's own or the
    // one around it.
    let cases: [PartlyReadItem; 11] = [
        PartlyReadItem {
            spaced: "class C;\n  int x = 1 module\nendclass\n",
            tight: "class C;\n  int x = 1module\nendclass\n",
            message: "expected `;`, found `module`",
            construct: CLASS_DECL,
            closer: KW_endclass,
            reported: &["module"],
        },
        PartlyReadItem {
            spaced: "class C;\n  rand int x;\n  constraint c { x == 1 ) }\nendclass\n",
            tight: "class C;\n  rand int x;\n  constraint c { x == 1) }\nendclass\n",
            message: "expected `;`, found `)`",
            construct: CLASS_DECL,
            closer: KW_endclass,
            reported: &[")"],
        },
        PartlyReadItem {
            spaced: "class C;\n  rand int x;\n  constraint c { x -> { x == 1 ) } }\nendclass\n",
            tight: "class C;\n  rand int x;\n  constraint c { x -> { x == 1) } }\nendclass\n",
            message: "expected `;`, found `)`",
            construct: CLASS_DECL,
            closer: KW_endclass,
            reported: &[")"],
        },
        PartlyReadItem {
            spaced: "module m;\n  int x;\n  initial randcase 1 : x = 1 ] endcase\nendmodule\n",
            tight: "module m;\n  int x;\n  initial randcase 1 : x = 1] endcase\nendmodule\n",
            message: "expected `;`, found `]`",
            construct: RANDCASE_STMT,
            closer: KW_endcase,
            reported: &["]"],
        },
        PartlyReadItem {
            spaced: "module m;\n  int x;\n  initial randsequence (a) a : b ] endsequence\nendmodule\n",
            tight: "module m;\n  int x;\n  initial randsequence (a) a : b] endsequence\nendmodule\n",
            message: "expected an expression, found `]`",
            construct: RANDSEQUENCE_STMT,
            closer: KW_endsequence,
            reported: &["]"],
        },
        PartlyReadItem {
            spaced:
                "module m;\n  int x;\n  initial randsequence (a) a : { x = (1) else } ; endsequence\nendmodule\n",
            tight:
                "module m;\n  int x;\n  initial randsequence (a) a : { x = (1)else } ; endsequence\nendmodule\n",
            message: "expected `;`, found `else`",
            construct: PRODUCTION_ITEM,
            closer: RBRACE,
            reported: &["else"],
        },
        PartlyReadItem {
            spaced:
                "module m;\n  int x;\n  initial randsequence (a) a : case (x) 1 : b := ] endcase ; endsequence\nendmodule\n",
            tight:
                "module m;\n  int x;\n  initial randsequence (a) a : case (x) 1 : b :=] endcase ; endsequence\nendmodule\n",
            message: "expected an expression, found `]`",
            construct: RANDSEQUENCE_STMT,
            closer: KW_endsequence,
            reported: &["]", "endcase", "; endsequence"],
        },
        PartlyReadItem {
            spaced:
                "module m;\n  logic x, y;\n  property p;\n    case (x) 1 : x |-> y ##1 ] endcase\n  endproperty\nendmodule\n",
            tight:
                "module m;\n  logic x, y;\n  property p;\n    case (x) 1 : x |-> y ##1] endcase\n  endproperty\nendmodule\n",
            message: "expected an expression, found `]`",
            construct: MODULE_DECL,
            closer: KW_endmodule,
            reported: &["]", "endproperty"],
        },
        PartlyReadItem {
            spaced:
                "module m;\n  int x;\n  initial clocking cb ;\n    x = (1) else\n  endclocking\nendmodule\n",
            tight:
                "module m;\n  int x;\n  initial clocking cb ;\n    x = (1)else\n  endclocking\nendmodule\n",
            message: "expected `;`, found `else`",
            construct: CLOCKING_BLOCK,
            closer: KW_endclocking,
            reported: &["else"],
        },
        PartlyReadItem {
            spaced: "module m;\n  int x;\n  covergroup cg;\n    option.member = 1 ]\n  endgroup\nendmodule\n",
            tight: "module m;\n  int x;\n  covergroup cg;\n    option.member = 1]\n  endgroup\nendmodule\n",
            message: "expected `;`, found `]`",
            construct: COVERGROUP_DECL,
            closer: KW_endgroup,
            reported: &["]"],
        },
        PartlyReadItem {
            spaced:
                "module m;\n  int x;\n  covergroup cg;\n    cp: coverpoint x { bins tl[] = (1 => 2), 5; }\n  endgroup\nendmodule\n",
            tight:
                "module m;\n  int x;\n  covergroup cg;\n    cp: coverpoint x { bins tl[] = (1 => 2),5; }\n  endgroup\nendmodule\n",
            message: "expected `;`, found `,`",
            construct: COVERPOINT_DECL,
            closer: RBRACE,
            reported: &[","],
        },
    ];
    for case in cases {
        for source in [case.spaced, case.tight] {
            let parse = iapyx_syntax::parse_systemverilog(source);
            let rendered = parse.render("t.sv");
            let expected: Vec<_> = case
                .reported
                .iter()
                .map(|needle| position(source, needle))
                .collect();
            assert_eq!(
                reported_positions(&parse, source),
                expected,
                "{source}\n{rendered}"
            );
            assert_eq!(parse.diagnostics()[0].message, case.message, "{source}");
            // The keyword that closes the construct still closes it.
            let node = parse.syntax().descendant(case.construct).unwrap();
            assert!(
                closes_with(&node, case.closer),
                "{source}\n{}",
                dump(&parse.syntax())
            );
            assert_eq!(parse.syntax().text(), source);
        }
    }
    // The items after the offending token are read whole, and the group
    // still closes.
    let source = "module m;\n  int x, y;\n  covergroup cg;\n    cp: coverpoint x { bins tl[] = (1 => 2), 5; }\n    cp2: coverpoint y;\n  endgroup\nendmodule\n";
    let parse = iapyx_syntax::parse_systemverilog(source);
    assert_eq!(
        reported_positions(&parse, source),
        [position(source, ", 5;")],
        "{}",
        parse.render("t.sv")
    );
    let points: Vec<_> = parse
        .syntax()
        .descendants()
        .filter(|node| node.kind() == COVERPOINT_DECL)
        .map(|node| node.text().to_string())
        .collect();
    assert_eq!(
        points,
        [
            "cp: coverpoint x { bins tl[] = (1 => 2), 5; }",
            "cp2: coverpoint y;"
        ],
        "{}",
        dump(&parse.syntax())
    );
    // The offending token may start the next item, which is read whole
    // and keeps the diagnostics of its own.
    let source = "class C;\n  int x = 1 rand int y\nendclass\n";
    let parse = iapyx_syntax::parse_systemverilog(source);
    assert_eq!(
        reported_positions(&parse, source),
        [position(source, "rand"), position(source, "endclass")],
        "{}",
        parse.render("t.sv")
    );
    let properties: Vec<_> = parse
        .syntax()
        .descendants()
        .filter(|node| node.kind() == VAR_DECL)
        .map(|node| node.text().to_string())
        .collect();
    assert_eq!(
        properties,
        ["int x = 1", "rand int y"],
        "{}",
        dump(&parse.syntax())
    );
}

#[test]
fn a_block_statement_or_case_item_stopped_at_the_token_it_reported_is_reported_once_there() {
    // An item of the two loops of the synthesizable half that read
    // statements or arms, the statements of a block and the arms of a
    // case, may read symbols before a token it cannot read, report that
    // token and leave it in place. The loop offers the token once more,
    // and nothing reports it again: a block offers it to a statement that
    // reads nothing of it, and a case to its recovery, `recover_stmts`.
    // Each pair of a row differs only in the white space before the
    // offending token.
    let cases: [PartlyReadItem; 2] = [
        PartlyReadItem {
            spaced: "module m;\n  int x;\n  initial begin x = 1 else end\nendmodule\n",
            tight: "module m;\n  int x;\n  initial begin x = 1else end\nendmodule\n",
            message: "expected `;`, found `else`",
            construct: SEQ_BLOCK,
            closer: KW_end,
            reported: &["else"],
        },
        PartlyReadItem {
            spaced: "module m;\n  int x;\n  initial case (x) 1 : x = 1 ] endcase\nendmodule\n",
            tight: "module m;\n  int x;\n  initial case (x) 1 : x = 1] endcase\nendmodule\n",
            message: "expected `;`, found `]`",
            construct: CASE_STMT,
            closer: KW_endcase,
            reported: &["]"],
        },
    ];
    for case in cases {
        for source in [case.spaced, case.tight] {
            let parse = iapyx_syntax::parse_systemverilog(source);
            let rendered = parse.render("t.sv");
            let expected: Vec<_> = case
                .reported
                .iter()
                .map(|needle| position(source, needle))
                .collect();
            assert_eq!(
                reported_positions(&parse, source),
                expected,
                "{source}\n{rendered}"
            );
            assert_eq!(parse.diagnostics()[0].message, case.message, "{source}");
            // The keyword that closes the construct still closes it.
            let node = parse.syntax().descendant(case.construct).unwrap();
            assert!(
                closes_with(&node, case.closer),
                "{source}\n{}",
                dump(&parse.syntax())
            );
            assert_eq!(parse.syntax().text(), source);
        }
    }
    // The items after the offending token are read whole, and the
    // construct still closes. A block keeps the statement that read
    // nothing of the token as a node of its own before the token.
    let source = "module m;\n  int x, y;\n  initial begin x = 1 else y = 2; end\nendmodule\n";
    let parse = iapyx_syntax::parse_systemverilog(source);
    assert_eq!(
        reported_positions(&parse, source),
        [position(source, "else")],
        "{}",
        parse.render("t.sv")
    );
    let block = parse.syntax().descendant(SEQ_BLOCK).unwrap();
    assert!(closes_with(&block, KW_end), "{}", dump(&parse.syntax()));
    let read: Vec<(SyntaxKind, String)> = block
        .children()
        .filter(|child| matches!(child.kind(), STMT | ERROR))
        .map(|child| (child.kind(), child.text().to_string()))
        .collect();
    assert_eq!(
        read,
        [
            (STMT, "x = 1".to_string()),
            (STMT, String::new()),
            (ERROR, "else".to_string()),
            (STMT, "y = 2;".to_string())
        ],
        "{}",
        dump(&parse.syntax())
    );
    let source =
        "module m;\n  int x, y;\n  initial case (x) 1 : x = 1 ] y : x = 2; endcase\nendmodule\n";
    let parse = iapyx_syntax::parse_systemverilog(source);
    assert_eq!(
        reported_positions(&parse, source),
        [position(source, "]")],
        "{}",
        parse.render("t.sv")
    );
    let case = parse.syntax().descendant(CASE_STMT).unwrap();
    assert!(closes_with(&case, KW_endcase), "{}", dump(&parse.syntax()));
    let read: Vec<(SyntaxKind, String)> = case
        .children()
        .filter(|child| matches!(child.kind(), CASE_ITEM | CASE_DEFAULT | ERROR))
        .map(|child| (child.kind(), child.text().to_string()))
        .collect();
    assert_eq!(
        read,
        [
            (CASE_ITEM, "1 : x = 1".to_string()),
            (ERROR, "]".to_string()),
            (CASE_ITEM, "y : x = 2;".to_string())
        ],
        "{}",
        dump(&parse.syntax())
    );
    // The offending token may start the next item, which is read whole
    // and keeps the diagnostics of its own.
    let cases: [(&str, &str, &str, &str, SyntaxKind, &str); 2] = [
        (
            "module m;\n  int x;\n  initial begin x = 1 if (x) y = ; end\nendmodule\n",
            "if",
            "; end",
            "expected `;`, found `if`",
            IF_STMT,
            "if (x) y = ;",
        ),
        (
            "module m;\n  int x;\n  initial case (x) 1 : x = 1 default : y = ; endcase\nendmodule\n",
            "default",
            "; endcase",
            "expected `;`, found `default`",
            CASE_DEFAULT,
            "default : y = ;",
        ),
    ];
    for (source, start, own, first, item, text) in cases {
        let parse = iapyx_syntax::parse_systemverilog(source);
        let rendered = parse.render("t.sv");
        assert_eq!(
            reported_positions(&parse, source),
            [position(source, start), position(source, own)],
            "{source}\n{rendered}"
        );
        let messages: Vec<&str> = parse
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [first, "expected an expression, found `;`"],
            "{source}\n{rendered}"
        );
        let node = parse.syntax().descendant(item).unwrap();
        assert_eq!(node.text(), text, "{source}\n{}", dump(&parse.syntax()));
    }
}

#[test]
fn a_function_or_task_statement_stopped_at_the_token_it_reported_is_reported_once_there() {
    // A statement of the body of a function or of a task may read
    // symbols before a token it cannot read, report that token and leave
    // it in place. The loop over the statements offers the token once
    // more, to a statement that reads nothing of it, and nothing reports
    // it again. Each pair of a row differs only in the white space before
    // the offending token.
    let cases: [PartlyReadItem; 2] = [
        PartlyReadItem {
            spaced:
                "module m;\n  int x;\n  function f;\n    x = 1 else\n  endfunction\nendmodule\n",
            tight: "module m;\n  int x;\n  function f;\n    x = 1else\n  endfunction\nendmodule\n",
            message: "expected `;`, found `else`",
            construct: FUNCTION_DECL,
            closer: KW_endfunction,
            reported: &["else"],
        },
        PartlyReadItem {
            spaced: "module m;\n  int x;\n  task t;\n    x = 1 else\n  endtask\nendmodule\n",
            tight: "module m;\n  int x;\n  task t;\n    x = 1else\n  endtask\nendmodule\n",
            message: "expected `;`, found `else`",
            construct: TASK_DECL,
            closer: KW_endtask,
            reported: &["else"],
        },
    ];
    for case in cases {
        for source in [case.spaced, case.tight] {
            let parse = iapyx_syntax::parse_systemverilog(source);
            let rendered = parse.render("t.sv");
            let expected: Vec<_> = case
                .reported
                .iter()
                .map(|needle| position(source, needle))
                .collect();
            assert_eq!(
                reported_positions(&parse, source),
                expected,
                "{source}\n{rendered}"
            );
            assert_eq!(parse.diagnostics()[0].message, case.message, "{source}");
            // The keyword that closes the construct still closes it.
            let node = parse.syntax().descendant(case.construct).unwrap();
            assert!(
                closes_with(&node, case.closer),
                "{source}\n{}",
                dump(&parse.syntax())
            );
            assert_eq!(parse.syntax().text(), source);
        }
    }
    // The declarations before the statements of a body may report the
    // token and leave it. The loop over the statements is offered the
    // token first and does not report it again.
    let cases: [(&str, SyntaxKind, SyntaxKind); 3] = [
        (
            "module m; function f; input a else endfunction endmodule\n",
            FUNCTION_DECL,
            KW_endfunction,
        ),
        (
            "module m; function f; int a else endfunction endmodule\n",
            FUNCTION_DECL,
            KW_endfunction,
        ),
        (
            "module m; task t; input a else endtask endmodule\n",
            TASK_DECL,
            KW_endtask,
        ),
    ];
    for (source, construct, closer) in cases {
        let parse = iapyx_syntax::parse_systemverilog(source);
        let rendered = parse.render("t.sv");
        assert_eq!(
            reported_positions(&parse, source),
            [position(source, "else")],
            "{source}\n{rendered}"
        );
        assert_eq!(
            parse.diagnostics()[0].message,
            "expected `;`, found `else`",
            "{source}"
        );
        let node = parse.syntax().descendant(construct).unwrap();
        assert!(
            closes_with(&node, closer),
            "{source}\n{}",
            dump(&parse.syntax())
        );
        assert_eq!(parse.syntax().text(), source);
    }
    // The offending token may start the next statement, which is read
    // whole and keeps the diagnostics of its own.
    let cases: [(&str, SyntaxKind, SyntaxKind); 2] = [
        (
            "module m; int x; function f; x = 1 if (x) y = ; endfunction endmodule\n",
            FUNCTION_DECL,
            KW_endfunction,
        ),
        (
            "module m; int x; task t; x = 1 if (x) y = ; endtask endmodule\n",
            TASK_DECL,
            KW_endtask,
        ),
    ];
    for (source, construct, closer) in cases {
        let parse = iapyx_syntax::parse_systemverilog(source);
        let rendered = parse.render("t.sv");
        assert_eq!(
            reported_positions(&parse, source),
            [position(source, "if"), position(source, "; end")],
            "{source}\n{rendered}"
        );
        let messages: Vec<&str> = parse
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "expected `;`, found `if`",
                "expected an expression, found `;`"
            ],
            "{source}\n{rendered}"
        );
        let node = parse.syntax().descendant(construct).unwrap();
        assert!(
            closes_with(&node, closer),
            "{source}\n{}",
            dump(&parse.syntax())
        );
        assert_eq!(parse.syntax().text(), source);
    }
    // A run of tokens that no statement reads is reported once at its
    // first token unless the statement before it was reported. After the
    // offending token the statement before is not reported, so the run
    // that follows is.
    let source = "module m; function f; input a ) ; reg r; x = r; endfunction endmodule\n";
    let parse = iapyx_syntax::parse_systemverilog(source);
    let rendered = parse.render("t.sv");
    assert_eq!(
        reported_positions(&parse, source),
        [position(source, ")"), position(source, "reg")],
        "{rendered}"
    );
    let node = parse.syntax().descendant(FUNCTION_DECL).unwrap();
    assert!(
        closes_with(&node, KW_endfunction),
        "{}",
        dump(&parse.syntax())
    );
    assert_eq!(parse.syntax().text(), source);
}

#[test]
fn a_statement_list_without_its_closer_ends_at_the_next_description() {
    // Each row is a list of statements in a module, or the productions
    // around one: the text before what closes it, the closer, and the
    // text after. Without the closer the list ends where the next
    // description starts, so the number of errors does not depend on how
    // much follows the mistake.
    let cases: [(&str, &str, &str); 7] = [
        ("initial begin y = 1;", "end", ""),
        ("function int f(input int n); f = n;", "endfunction", ""),
        ("task t(input int n); y = n;", "endtask", ""),
        (
            "initial randsequence (main) main : { y = 1;",
            "}",
            "; endsequence",
        ),
        (
            "initial randsequence (main) main : { y = 1;",
            "}; endsequence",
            "",
        ),
        (
            "initial randsequence (main) main : { y = 1; };",
            "endsequence",
            "",
        ),
        ("initial clocking cb; y = 1;", "endclocking", ""),
    ];
    for (before, closer, after) in cases {
        let source = |closer: &str, following: usize| {
            let mut source =
                format!("module a;\n  int y;\n  {before}\n  {closer}{after}\nendmodule\n");
            for index in 1..=following {
                source.push_str(&format!(
                    "module m{index};\n  int y;\n  initial y = 1;\nendmodule\n"
                ));
            }
            source
        };
        // The closer is all the source lacks.
        let whole = iapyx_syntax::parse_systemverilog(&source(closer, 1));
        assert!(whole.is_ok(), "{}", whole.render("t.sv"));
        let [one, ten] = [1, 10].map(|following| {
            let source = source("", following);
            let parse = iapyx_syntax::parse_systemverilog(&source);
            assert_eq!(parse.syntax().text(), source);
            parse
        });
        assert!(!one.is_ok(), "no `{closer}` after `{before}`");
        assert_eq!(
            one.diagnostics().len(),
            ten.diagnostics().len(),
            "no `{closer}` after `{before}`\n{}\n{}",
            one.render("one.sv"),
            ten.render("ten.sv")
        );
        // Recovery reads the header of the module after the mistake; each
        // later one is a description of its own.
        let modules: Vec<_> = ten
            .syntax()
            .children()
            .filter_map(ast::ModuleDecl::cast)
            .filter(|module| closes_with(module.syntax(), KW_endmodule))
            .filter_map(|module| module.name().map(str::to_string))
            .collect();
        for index in 2..=10 {
            assert!(
                modules.contains(&format!("m{index}")),
                "no `{closer}` after `{before}`: {modules:?}"
            );
        }
    }
}

/// The names of the modules at the root of the tree, in source order, that
/// close with their own `endmodule`.
fn whole_modules(parse: &iapyx_syntax::Parse) -> Vec<String> {
    parse
        .syntax()
        .children()
        .filter_map(ast::ModuleDecl::cast)
        .filter(|module| closes_with(module.syntax(), KW_endmodule))
        .filter_map(|module| module.name().map(str::to_string))
        .collect()
}

/// The attribute instances of each module at the root of the tree.
fn module_attributes(parse: &iapyx_syntax::Parse) -> Vec<String> {
    parse
        .syntax()
        .children()
        .filter_map(ast::ModuleDecl::cast)
        .map(|module| {
            let attributes = module.syntax().children();
            attributes
                .filter(|node| node.kind() == ATTRIBUTE)
                .map(|node| node.text().to_string())
                .collect()
        })
        .collect()
}

/// The text of each node at the root of the tree.
fn root_texts(parse: &iapyx_syntax::Parse) -> Vec<String> {
    let root = parse.syntax();
    root.children()
        .map(|node| node.text().to_string())
        .collect()
}

/// The text of each node at the root of the tree, without the white space
/// an unfinished expression keeps at its end.
fn trimmed_root_texts(parse: &iapyx_syntax::Parse) -> Vec<String> {
    let texts = root_texts(parse);
    texts
        .iter()
        .map(|text| text.trim_end().to_string())
        .collect()
}

#[test]
fn an_item_body_without_a_closer_ends_at_the_next_description() {
    // Each row is a body of items: what opens it and what closes it. The
    // function in it lacks its `endfunction`, so it reads the closer of
    // the body as a statement, with the name after it when there is one,
    // and the body ends at the next description too (§A.1.2, §A.1.4,
    // §A.1.9, §A.1.11 of IEEE 1800).
    for (open, close, label) in [
        ("class c;", "endclass", ""),
        ("class c;", "endclass", " : c"),
        ("package p;", "endpackage", ""),
        ("package p;", "endpackage", " : p"),
        ("interface i;", "endinterface", ""),
        ("interface i;", "endinterface", " : i"),
        ("program p;", "endprogram", ""),
        ("program p;", "endprogram", " : p"),
    ] {
        let names = |following: usize| -> Vec<String> {
            (1..=following).map(|index| format!("m{index}")).collect()
        };
        // The attributes before a module are part of it (§A.1.2), so the
        // function and the body around it both end before them.
        for attributes in ["", "(* keep *)", "(* a, b = 1 *) /* c */ (* keep *)"] {
            let source = |closer: &str, following: usize| {
                let mut source = format!(
                    "{open}\n  function int f(input int n);\n    f = n;\n  {closer}\n{close}{label}\n"
                );
                for index in 1..=following {
                    source.push_str(&format!(
                        "{attributes} module m{index};\n  int y;\n  initial y = 1;\nendmodule\n"
                    ));
                }
                source
            };
            let owned = |following: usize| vec![attributes.replace(" /* c */ ", ""); following];
            let [one, ten] = [1, 10].map(|following| {
                // The closer is all the source lacks.
                let whole = iapyx_syntax::parse_systemverilog(&source("endfunction", following));
                assert!(whole.is_ok(), "{}", whole.render("t.sv"));
                assert_eq!(whole_modules(&whole), names(following), "{open}");
                assert_eq!(module_attributes(&whole), owned(following), "{open}");

                let source = source("", following);
                let parse = iapyx_syntax::parse_systemverilog(&source);
                let rendered = parse.render("t.sv");
                assert_eq!(parse.syntax().text(), source);
                assert_eq!(
                    whole_modules(&parse),
                    names(following),
                    "{open}\n{rendered}"
                );
                assert_eq!(module_attributes(&parse), owned(following), "{open}");
                rendered
            });
            assert_eq!(
                one,
                format!("t.sv:5:1: error: expected a statement, found `{close}`\n")
            );
            assert_eq!(one, ten, "{open} {close}{label} {attributes}");
        }
    }
}

#[test]
fn a_module_item_without_its_closer_preserves_following_descriptions() {
    use Language::{SystemVerilog, Verilog2005};
    for (language, item, closer) in [
        (
            SystemVerilog,
            "function int f(input int n); f = n;",
            "endfunction",
        ),
        (
            Verilog2005,
            "function integer f(input integer n); f = n;",
            "endfunction",
        ),
        (SystemVerilog, "generate wire w;", "endgenerate"),
        (SystemVerilog, "if (1) begin : g wire w;", "end"),
        (SystemVerilog, "specify specparam t = 1;", "endspecify"),
    ] {
        for (kind, keyword, body) in [
            (PACKAGE_DECL, "package", "; int y; endpackage"),
            (PACKAGE_DECL, "package automatic", "; int y; endpackage"),
            (PACKAGE_DECL, "package static", "; int y; endpackage"),
            (
                UDP_DECL,
                "primitive",
                "(q, a); output q; input a; table 0 : 0; 1 : 1; endtable endprimitive",
            ),
            (CONFIG_DECL, "config", "; design a; endconfig"),
            (MODULE_DECL, "module", "; wire y; endmodule"),
        ] {
            if kind == PACKAGE_DECL && !language.is_systemverilog() {
                continue;
            }
            let [one, ten] = [1, 10].map(|count| {
                let following: Vec<_> = (1..=count)
                    .map(|n| format!("{keyword} x{n}{body}"))
                    .collect();
                let parse = |end: &str| {
                    let source = format!(
                        "module a;\n{item}\n{end}\nendmodule\n{}\n",
                        following.join("\n")
                    );
                    let parse = language.parse(&source);
                    assert_eq!(parse.syntax().text(), source);
                    let roots: Vec<_> = parse
                        .syntax()
                        .children()
                        .skip(1)
                        .filter(|node| node.kind() == kind)
                        .map(|node| node.text().to_string())
                        .collect();
                    if kind == MODULE_DECL && end.is_empty() {
                        // A module may nest another module. Recovery can
                        // consume the first one while its body is open.
                        assert!(roots.ends_with(&following[1..]), "{source}\n{roots:?}");
                    } else {
                        assert_eq!(roots, following, "{source}\n{}", parse.render("t.sv"));
                    }
                    parse
                };
                let whole = parse(closer);
                assert!(whole.is_ok(), "{}", whole.render("t.sv"));
                let broken = parse("");
                assert!(!broken.is_ok(), "{item} without `{closer}`");
                broken.diagnostics().len()
            });
            assert_eq!(
                one, ten,
                "{language:?}: missing `{closer}` before {keyword}"
            );
        }
    }
}

#[test]
fn a_program_declaration_is_a_module_item_but_not_a_generate_item() {
    let program = "program p; int y; endprogram";
    let parse = iapyx_syntax::parse_systemverilog(&format!("module m; {program} endmodule"));
    assert!(parse.is_ok(), "{}", parse.render("t.sv"));
    let module = parse.syntax().child_node(MODULE_DECL).unwrap();
    let item = module.child_node(MODULE_ITEM).unwrap();
    assert_eq!(item.child_node(PROGRAM_DECL).unwrap().text(), program);

    let source = format!("module m; generate {program} endgenerate endmodule");
    let parse = iapyx_syntax::parse_systemverilog(&source);
    assert!(!parse.is_ok(), "{source}");
    assert_eq!(parse.syntax().text(), source);
}

/// A program written with an `@` before each generate region that is nested:
/// the program without its marks, and what the parser reports of it.
fn nested_regions(marked: &str) -> (String, String) {
    let mut source = String::new();
    let mut expected = String::new();
    for (index, piece) in marked.split('@').enumerate() {
        if index > 0 {
            let line = source.matches('\n').count() + 1;
            let column = source.len() - source.rfind('\n').map_or(0, |newline| newline + 1) + 1;
            expected.push_str(&format!(
                "t:{line}:{column}: error: a generate region may not stand inside another \
                 generate region or a generate block\n"
            ));
        }
        source.push_str(piece);
    }
    (source, expected)
}

/// A generate region is an item of a body and not a `generate_item`: a
/// region or a generate block of a module or an interface holds none (IEEE
/// 1364-2005 A.1.4, A.4.2; IEEE 1800 A.1.4, A.1.6, A.4.2), and one of a
/// program is read alike. Each nested one is one error at its `generate`,
/// and the text is read on.
#[test]
fn a_generate_region_inside_a_region_or_a_generate_block_is_reported_once_at_its_keyword() {
    use Language::{SystemVerilog, Verilog2005};
    let both: &[Language] = &[Verilog2005, SystemVerilog];
    let later: &[Language] = &[SystemVerilog];
    for (languages, marked) in [
        // In a region, beside other items, after an attribute, empty, and at
        // each depth.
        (both, "module m;\n  generate @generate wire t; endgenerate endgenerate\nendmodule\n"),
        (both, "module m;\n  generate wire a; @generate wire t; endgenerate wire b; endgenerate\nendmodule\n"),
        (both, "module m;\n  generate (* keep = 1 *) @generate wire t; endgenerate endgenerate\nendmodule\n"),
        (both, "module m;\n  generate @generate endgenerate @generate endgenerate endgenerate\nendmodule\n"),
        (both, "module m;\n  generate @generate @generate wire t; endgenerate endgenerate endgenerate\nendmodule\n"),
        // In a block that stands in a region: of a conditional, of a case, of
        // a loop and of no construct, and as a branch without `begin`.
        (both, "module m;\n  generate if (1) begin : g @generate wire t; endgenerate end endgenerate\nendmodule\n"),
        (both, "module m;\n  generate case (1) 1: begin : g @generate wire t; endgenerate end endcase endgenerate\nendmodule\n"),
        (both, "module m;\n  genvar i;\n  generate for (i = 0; i < 2; i = i + 1) begin : g @generate wire t; endgenerate end endgenerate\nendmodule\n"),
        (both, "module m;\n  generate begin : g @generate wire t; endgenerate end endgenerate\nendmodule\n"),
        (both, "module m;\n  generate if (1) @generate wire t; endgenerate else @generate wire u; endgenerate endgenerate\nendmodule\n"),
        (both, "module m;\n  generate if (0) @generate endgenerate else @generate endgenerate endgenerate\nendmodule\n"),
        // In a block or a branch with no region around it.
        (later, "module m;\n  if (1) begin : g @generate wire t; endgenerate wire u; end\nendmodule\n"),
        (later, "module m;\n  if (0) begin : g end else begin : h @generate wire t; endgenerate end\nendmodule\n"),
        (later, "module m;\n  case (1) 0: @generate wire a; endgenerate default: begin @generate wire b; endgenerate end endcase\nendmodule\n"),
        (later, "module m;\n  for (genvar i = 0; i < 2; i++) begin : g @generate wire t; endgenerate end\nendmodule\n"),
        (later, "module m;\n  for (genvar i = 0; i < 2; i++) @generate wire t; endgenerate\nendmodule\n"),
        // In the other bodies a region is an item of.
        (later, "interface i;\n  generate @generate wire t; endgenerate endgenerate\nendinterface\n"),
        (later, "interface i;\n  if (1) begin : g @generate wire t; endgenerate end\nendinterface\n"),
        (later, "program p;\n  generate @generate wire t; endgenerate endgenerate\nendprogram\n"),
        (later, "program p;\n  if (1) begin : g @generate wire t; endgenerate end\nendprogram\n"),
        // What stays accepted: a region of a body, two side by side, and a
        // region nested in a checker, whose `generate_item` is a
        // `checker_or_generate_item`, which derives one (IEEE 1800 A.1.8).
        (both, "module m;\n  generate wire t; endgenerate\nendmodule\n"),
        (both, "module m;\n  generate wire t; endgenerate generate wire u; endgenerate\nendmodule\n"),
        (later, "interface i;\n  generate wire t; endgenerate\nendinterface\n"),
        (later, "program p;\n  generate wire t; endgenerate\nendprogram\n"),
        (later, "checker c;\n  generate logic t; endgenerate\nendchecker\n"),
        (later, "checker c;\n  generate generate logic t; endgenerate endgenerate\nendchecker\n"),
        (later, "checker c;\n  if (1) begin : g generate logic t; endgenerate end\nendchecker\n"),
        (later, "module m;\n  checker c; generate generate logic t; endgenerate endgenerate endchecker\nendmodule\n"),
    ] {
        let (source, expected) = nested_regions(marked);
        for language in languages {
            let parsed = language.parse(&source);
            assert_eq!(parsed.render("t"), expected, "{language:?}: {source}");
            assert_eq!(parsed.syntax().text(), source, "the tree does not round-trip");
        }
    }
}

/// The view reads the items of a nested generate region where the region
/// stands, at any depth, so nothing that names one of them is reported for
/// the nesting.
#[test]
fn the_items_of_a_nested_generate_region_are_read_where_the_region_stands() {
    fn wires(items: impl Iterator<Item = ast::GenerateItem>) -> Vec<String> {
        items
            .map(|item| match item.kind() {
                ast::GenerateKind::Item(Item::Net(net)) => net
                    .syntax()
                    .child_node(DECL_ITEM)
                    .and_then(ast::DeclItem::cast)
                    .and_then(|declared| declared.name().map(str::to_owned))
                    .expect("a name"),
                kind => panic!("not a net: {kind:?}"),
            })
            .collect()
    }
    const ITEMS: &str = "wire a; generate wire b; generate wire c; endgenerate wire d; \
                         endgenerate generate endgenerate wire e;";
    for (source, kind) in [
        (
            format!("module m; generate {ITEMS} endgenerate endmodule"),
            GENERATE_REGION,
        ),
        (
            format!("module m; generate if (1) begin : g {ITEMS} end endgenerate endmodule"),
            GENERATE_BLOCK,
        ),
    ] {
        let parsed = parse(&source);
        let node = parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == kind)
            .expect("the construct");
        let found = if kind == GENERATE_BLOCK {
            wires(ast::GenerateBlock::cast(node).unwrap().items())
        } else {
            wires(ast::GenerateRegion::cast(node).unwrap().items())
        };
        assert_eq!(found, ["a", "b", "c", "d", "e"], "{source}");
    }
}

/// A region that lacks its `endgenerate` leaves the next one inside it: the
/// nesting and the missing keyword are both reported.
#[test]
fn a_generate_region_after_one_without_its_closer_is_reported_with_the_missing_closer() {
    for body in ["wire b;", ""] {
        let source =
            format!("module m;\n  generate wire a;\n  generate {body} endgenerate\nendmodule\n");
        let parsed = parse(&source);
        assert_eq!(
            reported_positions(&parsed, &source),
            [(3, 3), (4, 1)],
            "{source}\n{}",
            parsed.render("t")
        );
    }
}

#[test]
fn a_statement_list_without_its_closer_leaves_the_next_description_whole() {
    // The list ends at the first token of the description, which is its
    // keyword, an attribute instance or the `extern` of a program declared
    // elsewhere (§A.1.2 of IEEE 1800), and what closes the list does not
    // read it. Nor does a statement that stops short, whatever it lacks:
    // its `;`, its body, an operand, an argument or its `(`.
    for list in [
        "f = n;",
        "begin f = n;",
        "fork f = n;",
        "case (n) 1: f = n;",
        "randcase 1: f = n;",
        "randsequence (main) main : { f = n; };",
        "f = n",
        "f = n +",
        "f = n ?",
        "f = !",
        "f = '{n",
        "f = q[",
        "if",
        "if (n)",
        "if (n) f = n; else",
        "do",
        "forever",
        "return",
        "assert (n ->",
        "g(",
        "g(n,",
        "$display(\"a\",",
        "randsequence (main) main : a |",
    ] {
        for description in [
            "module x; endmodule",
            "macromodule x; endmodule",
            "package x; int y; endpackage",
            "interface x; int y; endinterface",
            "program x; int y; endprogram",
            "config x; design a; endconfig",
            "extern program x;",
            "extern module x;",
            "extern macromodule x;",
            "extern interface x;",
            "(* keep *) module x; endmodule",
            "(* a, b = 1 *) (* keep *) package x; int y; endpackage",
            "(* keep *) extern program x;",
            "(* keep *) extern module x;",
            "(* keep *) extern macromodule x;",
            "(* keep *) extern interface x;",
        ] {
            // The function is an item of a class, or of the compilation
            // unit (§3.12.1).
            for open in ["class c;\n", ""] {
                let body = format!("{open}function int f(input int n);\n    {list}");
                let source = format!("{body}\n{description}\nclass good; endclass\n");
                let parse = iapyx_syntax::parse_systemverilog(&source);
                assert_eq!(
                    trimmed_root_texts(&parse),
                    [&body[..], description, "class good; endclass"],
                    "{}",
                    parse.render("t.sv")
                );
                assert_eq!(
                    reported_positions(&parse, &source),
                    [position(&source, description)],
                    "{source}{}",
                    parse.render("t.sv")
                );
                assert_eq!(parse.syntax().text(), source);
            }
        }
    }

    // A statement that is reported before the description is skipped only
    // up to it: tokens no statement reads, a parenthesized left-hand side,
    // a block in the place of a production, and declarators and members
    // that lack their names.
    for list in [
        "f = n; wire",
        "(f) = n",
        "(f) = (n",
        "randsequence (main) main : begin f = n;",
        "int",
        "int k,",
        "struct { int a; int",
    ] {
        for description in [
            "module x; endmodule",
            "extern program x;",
            "(* a, b = 1 *) (* keep *) module x; endmodule",
        ] {
            let body = format!("function int f(input int n);\n    {list}");
            let source = format!("{body}\n{description}\nclass good; endclass\n");
            let parse = iapyx_syntax::parse_systemverilog(&source);
            assert_eq!(
                trimmed_root_texts(&parse),
                [&body[..], description, "class good; endclass"],
                "{}",
                parse.render("t.sv")
            );
            assert_eq!(parse.syntax().text(), source);
        }
    }

    // At the end of the file a `fork` lacks its `join`, as any list lacks
    // its closer.
    let parse = iapyx_syntax::parse_systemverilog("module m; initial fork x = 1;");
    assert_eq!(
        parse.render("t.sv"),
        "t.sv:1:30: error: expected `join`, found the end of the file\n"
    );
}

#[test]
fn root_recovery_preserves_an_extern_header() {
    let source = "@\n(* keep *) extern module x;\nmodule good; endmodule";
    let parsed = iapyx_syntax::parse_systemverilog(source);
    assert_eq!(reported_positions(&parsed, source), [position(source, "@")]);
    assert_eq!(
        trimmed_root_texts(&parsed),
        ["@", "(* keep *) extern module x;", "module good; endmodule"]
    );
}

#[test]
fn an_item_body_ends_only_at_a_description_it_cannot_hold() {
    // A body that lacks its closer ends at a description that is no item
    // of it, which keeps the attributes before it: one diagnostic, at the
    // description.
    const MODULE: &str = "(* keep *) module x; endmodule";
    const MACROMODULE: &str = "macromodule x; endmodule";
    const PRIMITIVE: &str =
        "primitive x(q, a); output q; input a; table 0 : 0; 1 : 1; endtable endprimitive";
    const CONFIG: &str = "config x; design a; endconfig";
    const PACKAGE: &str = "package x; int y; endpackage";
    const PACKAGE_AUTOMATIC: &str = "package automatic x; int y; endpackage";
    const PACKAGE_STATIC: &str = "package static x; int y; endpackage";
    const INTERFACE: &str = "interface x; int y; endinterface";
    const PROGRAM: &str = "program automatic x; int y; endprogram";
    const EXTERN_PROGRAM: &str = "extern program x;";
    let nested_nowhere = [
        MODULE,
        MACROMODULE,
        PRIMITIVE,
        CONFIG,
        PACKAGE,
        PACKAGE_AUTOMATIC,
        PACKAGE_STATIC,
        "extern module x;",
        "(* keep *) extern macromodule x;",
    ];
    let every = [
        &nested_nowhere[..],
        &[INTERFACE, PROGRAM, EXTERN_PROGRAM, "extern interface x;"],
    ]
    .concat();
    for (open, close, outside) in [
        (
            "module m;",
            "endmodule",
            &[
                PRIMITIVE,
                CONFIG,
                PACKAGE,
                "(* keep *) package x; endpackage",
            ][..],
        ),
        ("class c;", "endclass", &every[..]),
        ("package p;", "endpackage", &every[..]),
        ("program p;", "endprogram", &every[..]),
        // An interface holds interfaces and programs (§A.1.6).
        ("interface i;", "endinterface", &nested_nowhere[..]),
    ] {
        for description in outside {
            let source = format!("{open} int z;\n{description}\nclass good; endclass\n");
            let parse = iapyx_syntax::parse_systemverilog(&source);
            let keyword = description
                .trim_start_matches("(* keep *) ")
                .split(' ')
                .next()
                .unwrap();
            let found = if description.starts_with("(*") {
                "("
            } else {
                keyword
            };
            assert_eq!(
                parse.render("t.sv"),
                format!("t.sv:2:1: error: expected `{close}`, found `{found}`\n"),
                "{source}"
            );
            assert_eq!(
                root_texts(&parse),
                [
                    &format!("{open} int z;")[..],
                    description,
                    "class good; endclass"
                ]
            );
            assert_eq!(parse.syntax().text(), source);
        }
    }

    // What a body may hold does not end it.
    for source in [
        "class c; interface class ic; endclass int z; endclass",
        "class c; (* keep *) interface class ic; endclass int z; endclass",
        "class c; extern function void f(); extern task t(); int z; endclass",
        "package p; interface class ic; endclass int z; endpackage",
        "program p; interface class ic; endclass int z; endprogram",
        "interface i; interface class ic; endclass int z; endinterface",
        "interface i; program p; endprogram int z; endinterface",
        "interface i; program automatic p; endprogram int z; endinterface",
        // A module holds modules and interfaces, and an interface holds
        // interfaces (§A.1.4, §A.1.6).
        "module m; module x; endmodule int z; endmodule",
        "module m; (* keep *) macromodule x; endmodule int z; endmodule",
        "module m; module automatic x; endmodule int z; endmodule",
        "module m; interface x; endinterface int z; endmodule",
        "interface i; (* keep *) interface x; endinterface int z; endinterface",
    ] {
        let parse = iapyx_syntax::parse_systemverilog(source);
        assert!(parse.is_ok(), "{}", parse.render("t.sv"));
        assert_eq!(root_texts(&parse), [source]);
    }

    // Nor does a keyword that names no description: it is reported, and
    // the items after it are read.
    let parse = iapyx_syntax::parse_systemverilog("class c; module int z; endclass");
    assert_eq!(
        parse.render("t.sv"),
        "t.sv:1:10: error: expected a module item, found `module`\n"
    );
    assert_eq!(root_texts(&parse).len(), 1);

    // An attribute instance that lacks its `*)` does not reach into the
    // next one, whose description ends the body.
    let source = "class c; (* a ; (* keep *) module x; endmodule";
    let parse = iapyx_syntax::parse_systemverilog(source);
    assert_eq!(
        root_texts(&parse),
        ["class c; (* a ;", "(* keep *) module x; endmodule"],
        "{}",
        parse.render("t.sv")
    );

    // An anonymous program is an item of a package (§A.1.11). It is not
    // read yet, and the package goes on after it.
    let parse = iapyx_syntax::parse_systemverilog(
        "package p; program; class c; endclass endprogram int z; endpackage",
    );
    assert_eq!(
        parse.render("t.sv"),
        "t.sv:1:19: error: expected a module name\n"
    );
    assert_eq!(root_texts(&parse).len(), 1);
}

#[test]
fn a_package_declaration_reads_a_lifetime_before_its_name() {
    // `package_declaration` of IEEE 1800-2017 reads `package [ lifetime ]
    // package_identifier ;`, with `lifetime ::= static | automatic`
    // (§A.2.1.3). Icarus Verilog 13.0 (`-g2012`) and Verilator 5.054 accept
    // both forms. The keyword is a token of the declaration itself, before
    // its name, as a class's is.
    for (lifetime, kind) in [("automatic", KW_automatic), ("static", KW_static)] {
        for (attributes, label) in [("", ""), ("(* keep *) ", ""), ("", " : p")] {
            let source = format!("{attributes}package {lifetime} p; int y; endpackage{label}");
            let parse = iapyx_syntax::parse_systemverilog(&source);
            assert!(parse.is_ok(), "{}", parse.render("t.sv"));
            assert_eq!(parse.syntax().text(), source);
            assert_eq!(root_texts(&parse), [source.as_str()], "{source}");
            let package = parse.syntax().child_node(PACKAGE_DECL).unwrap();
            let shape: Vec<_> = package
                .children_with_tokens()
                .filter(|element| !element.kind().is_trivia())
                .map(|element| element.kind())
                .collect();
            let attribute: &[SyntaxKind] = if attributes.is_empty() {
                &[]
            } else {
                &[ATTRIBUTE]
            };
            let end_label: &[SyntaxKind] = if label.is_empty() {
                &[]
            } else {
                &[COLON, NAME]
            };
            let expected: Vec<SyntaxKind> = attribute
                .iter()
                .copied()
                .chain([KW_package, kind, NAME, SEMI, MODULE_ITEM, KW_endpackage])
                .chain(end_label.iter().copied())
                .collect();
            assert_eq!(shape, expected, "{source}\n{}", dump(&parse.syntax()));
            let package = ast::PackageDecl::cast(package).unwrap();
            assert_eq!(package.name(), Some("p"), "{source}");
            let items: Vec<_> = package
                .items()
                .map(|item| item.syntax().text().to_string())
                .collect();
            assert_eq!(items, ["int y;"], "{source}");
        }
    }
}

#[test]
fn a_stuck_item_is_reported_once_with_or_without_white_space_before_it() {
    // Each pair differs only in the white space before the offending
    // token, which the item's node emits before it reads anything.
    let cases: [(&str, &str, &str, &str); 3] = [
        (
            "module m;\n  specify\n    (a => b) = 1;\n    wire\n  endspecify\nendmodule\n",
            "module m;\n  specify\n    (a => b) = 1;wire\n  endspecify\nendmodule\n",
            "wire",
            "expected a specify item, found `wire`",
        ),
        (
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1;\n    +\n  endtable\nendprimitive\n",
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1;+\n  endtable\nendprimitive\n",
            "+",
            "expected a table symbol, found `+`",
        ),
        (
            "config c;\n  design lib.top;\n  wire\nendconfig\n",
            "config c;\n  design lib.top;wire\nendconfig\n",
            "wire",
            "expected a configuration clause, found `wire`",
        ),
    ];
    for (spaced, tight, offending, message) in cases {
        for source in [spaced, tight] {
            let parse = parse(source);
            let rendered = parse.render("t.v");
            let named: Vec<_> = parse
                .diagnostics()
                .iter()
                .filter(|diagnostic| diagnostic.message == message)
                .collect();
            assert_eq!(named.len(), 1, "{source}\n{rendered}");
            let span = parse.line_index().span(source, named[0].range.start);
            assert_eq!(
                (span.line, span.column),
                position(source, offending),
                "{source}\n{rendered}"
            );
            assert_eq!(parse.syntax().text(), source);
        }
    }
}

/// Whether `keyword` is a token directly under `node`: the construct
/// closed with it, and no recovery inside swallowed it.
fn closes_with(node: &SyntaxNode, keyword: SyntaxKind) -> bool {
    node.children_with_tokens()
        .filter_map(|element| element.into_token())
        .any(|token| token.kind() == keyword)
}

#[test]
fn a_stuck_item_does_not_recover_past_the_keyword_that_closes_its_construct() {
    // Each pair differs only in the white space before the offending
    // token. It is reported once, and the recovery leaves the keyword
    // that closes the construct for the construct to read.
    let cases: [(&str, &str, &str, SyntaxKind, SyntaxKind); 2] = [
        (
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1;\n    +\n  endtable\nendprimitive\n",
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1;+\n  endtable\nendprimitive\n",
            "expected a table symbol, found `+`",
            UDP_DECL,
            KW_endprimitive,
        ),
        (
            "config c;\n  design top;\n  +\nendconfig\nmodule later; endmodule\n",
            "config c;\n  design top;+\nendconfig\nmodule later; endmodule\n",
            "expected a configuration clause, found `+`",
            CONFIG_DECL,
            KW_endconfig,
        ),
    ];
    for (spaced, tight, message, construct, closer) in cases {
        for source in [spaced, tight] {
            let parse = parse(source);
            let diagnostics = parse.diagnostics();
            assert_eq!(diagnostics.len(), 1, "{source}\n{}", parse.render("t.v"));
            assert_eq!(diagnostics[0].message, message, "{source}");
            let span = parse.line_index().span(source, diagnostics[0].range.start);
            assert_eq!((span.line, span.column), position(source, "+"), "{source}");
            let root = parse.syntax();
            let node = root.child_node(construct).unwrap();
            assert!(closes_with(&node, closer), "{source}\n{}", dump(&root));
            assert_eq!(root.text(), source);
        }
    }
    // `endtable` closes the table inside the primitive.
    let parsed = parse(
        "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1;\n    +\n  endtable\nendprimitive\n",
    );
    let table = parsed.syntax().descendant(UDP_TABLE).unwrap();
    assert!(
        closes_with(&table, KW_endtable),
        "{}",
        dump(&parsed.syntax())
    );
    // The module after the configuration is a description of its own.
    let parsed = parse("config c;\n  design top;\n  +\nendconfig\nmodule later; endmodule\n");
    let later = ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    assert_eq!(later.name(), Some("later"));
}

#[test]
fn the_item_before_a_closer_is_reported_once_and_the_closer_closes_its_construct() {
    // Each malformed item produces one diagnostic and leaves the
    // closing token for the enclosing construct to read.
    let cases: [(&str, SyntaxKind, SyntaxKind); 6] = [
        (
            "module m;\n  wire w\nendmodule\n",
            MODULE_DECL,
            KW_endmodule,
        ),
        (
            "module m;\n  specify\n    (a => b) = 1\n  endspecify\nendmodule\n",
            SPECIFY_BLOCK,
            KW_endspecify,
        ),
        (
            "module m;\n  generate\n    wire w\n  endgenerate\nendmodule\n",
            GENERATE_REGION,
            KW_endgenerate,
        ),
        (
            "module m;\n  generate\n    begin : b\n      wire w\n    end\n  endgenerate\nendmodule\n",
            GENERATE_BLOCK,
            KW_end,
        ),
        (
            "primitive p(o, i);\n  output o;\n  input i;\n  table\n    0 : 1 : 1\n  endtable\nendprimitive\n",
            UDP_TABLE,
            KW_endtable,
        ),
        (
            "config c;\n  design top\nendconfig\n",
            CONFIG_DECL,
            KW_endconfig,
        ),
    ];
    let systemverilog = [
        (
            "interface i;\n  logic a\nendinterface\n",
            INTERFACE_DECL,
            KW_endinterface,
        ),
        (
            "package p;\n  logic a\nendpackage\n",
            PACKAGE_DECL,
            KW_endpackage,
        ),
        (
            "class C; constraint c { x > 0 } endclass",
            CONSTRAINT_BLOCK,
            RBRACE,
        ),
        (
            "class C; constraint c { if (x) { y > 0 } } endclass",
            CONSTRAINT_BLOCK,
            RBRACE,
        ),
        (
            "module m; initial randcase   end endcase endmodule",
            RANDCASE_STMT,
            KW_endcase,
        ),
        (
            "module m; initial randsequence   end endsequence endmodule",
            RANDSEQUENCE_STMT,
            KW_endsequence,
        ),
        (
            "module m; initial randsequence (p) p: { x = 1 }; endsequence endmodule",
            PRODUCTION_ITEM,
            RBRACE,
        ),
        (
            "module m; initial randsequence (p) p: { } b endsequence endmodule",
            RANDSEQUENCE_STMT,
            KW_endsequence,
        ),
        (
            "module m; initial randsequence (p) p: case (x) 0: b + endcase; endsequence endmodule",
            PROPERTY_CASE,
            KW_endcase,
        ),
        ("property p(a,   , b); a; endproperty", ARG_LIST, RPAREN),
        (
            "property p; case (x) 0:   endcase endproperty",
            PROPERTY_CASE,
            KW_endcase,
        ),
        (
            "module m; clocking cb @(clk); input a endclocking endmodule",
            CLOCKING_DECL,
            KW_endclocking,
        ),
        (
            "module m; initial clocking cb;   end endclocking endmodule",
            CLOCKING_BLOCK,
            KW_endclocking,
        ),
        (
            "module m; covergroup cg(int a,   , int b); endgroup endmodule",
            ARG_LIST,
            RPAREN,
        ),
        (
            "module m; covergroup cg; a: coverpoint x endgroup endmodule",
            COVERGROUP_DECL,
            KW_endgroup,
        ),
        (
            "module m; covergroup cg; a: coverpoint x { bins b = {1} } endgroup endmodule",
            COVERPOINT_DECL,
            RBRACE,
        ),
    ];
    for (source, construct, closer) in cases {
        let parse = parse(source);
        assert_eq!(
            parse.diagnostics().len(),
            1,
            "{source}\n{}",
            parse.render("t.v")
        );
        let node = parse.syntax().descendant(construct).unwrap();
        assert!(
            closes_with(&node, closer),
            "{source}\n{}",
            dump(&parse.syntax())
        );
        assert_eq!(parse.syntax().text(), source);
    }
    for (source, construct, closer) in systemverilog {
        let parse = iapyx_syntax::parse_systemverilog(source);
        assert_eq!(
            parse.diagnostics().len(),
            1,
            "{source}\n{}",
            parse.render("t.sv")
        );
        let nodes: Vec<_> = parse
            .syntax()
            .descendants()
            .filter(|node| node.kind() == construct)
            .collect();
        assert!(
            !nodes.is_empty() && nodes.iter().all(|node| closes_with(node, closer)),
            "{source}\n{}",
            dump(&parse.syntax())
        );
        assert_eq!(parse.syntax().text(), source);
    }
}

#[test]
fn a_stray_token_after_a_statement_is_reported_once_and_the_statements_around_it_are_whole() {
    // A token that cannot start a statement and that no statement reads,
    // after a good statement: it is reported once, at the token, in every
    // loop that reads statements, and the statements and the closer around
    // it are whole. Each pair differs only in the white space before the
    // offending token.
    let cases: [(&str, &str, &str, SyntaxKind, SyntaxKind); 6] = [
        (
            "module m;\n  initial begin\n    x = 1;\n    +\n    y = 2;\n  end\nendmodule\n",
            "module m;\n  initial begin\n    x = 1;+\n    y = 2;\n  end\nendmodule\n",
            "+",
            SEQ_BLOCK,
            KW_end,
        ),
        (
            "module m;\n  initial fork\n    x = 1;\n    )\n    y = 2;\n  join\nendmodule\n",
            "module m;\n  initial fork\n    x = 1;)\n    y = 2;\n  join\nendmodule\n",
            ")",
            PAR_BLOCK,
            KW_join,
        ),
        (
            "module m;\n  function f;\n    x = 1;\n    )\n    y = 2;\n  endfunction\nendmodule\n",
            "module m;\n  function f;\n    x = 1;)\n    y = 2;\n  endfunction\nendmodule\n",
            ")",
            FUNCTION_DECL,
            KW_endfunction,
        ),
        (
            "module m;\n  function f;\n    begin\n      x = 1;\n      +\n      y = 2;\n    end\n  endfunction\nendmodule\n",
            "module m;\n  function f;\n    begin\n      x = 1;+\n      y = 2;\n    end\n  endfunction\nendmodule\n",
            "+",
            SEQ_BLOCK,
            KW_end,
        ),
        (
            "module m;\n  task t;\n    x = 1;\n    +\n    y = 2;\n  endtask\nendmodule\n",
            "module m;\n  task t;\n    x = 1;+\n    y = 2;\n  endtask\nendmodule\n",
            "+",
            TASK_DECL,
            KW_endtask,
        ),
        (
            "module m;\n  task t;\n    begin\n      x = 1;\n      )\n      y = 2;\n    end\n  endtask\nendmodule\n",
            "module m;\n  task t;\n    begin\n      x = 1;)\n      y = 2;\n    end\n  endtask\nendmodule\n",
            ")",
            SEQ_BLOCK,
            KW_end,
        ),
    ];
    for (spaced, tight, stray, construct, closer) in cases {
        for source in [spaced, tight] {
            let parse = parse(source);
            let rendered = parse.render("t.v");
            let diagnostics = parse.diagnostics();
            assert_eq!(diagnostics.len(), 1, "{source}\n{rendered}");
            assert_eq!(
                diagnostics[0].message,
                format!("expected a statement, found `{stray}`"),
                "{source}"
            );
            let span = parse.line_index().span(source, diagnostics[0].range.start);
            assert_eq!(
                (span.line, span.column),
                position(source, stray),
                "{source}\n{rendered}"
            );
            let root = parse.syntax();
            let node = root.descendant(construct).unwrap();
            assert!(closes_with(&node, closer), "{source}\n{}", dump(&root));
            // The statements before and after are whole, and the recovery
            // holds the stray token alone.
            let read: Vec<(SyntaxKind, String)> = node
                .children()
                .filter(|child| matches!(child.kind(), STMT | ERROR))
                .map(|child| (child.kind(), child.text().to_string()))
                .collect();
            assert_eq!(
                read,
                [
                    (STMT, "x = 1;".to_string()),
                    (ERROR, stray.to_string()),
                    (STMT, "y = 2;".to_string())
                ],
                "{source}\n{}",
                dump(&root)
            );
            // A function, a task or a module around it closes with its
            // keyword.
            for (enclosing, keyword) in [
                (FUNCTION_DECL, KW_endfunction),
                (TASK_DECL, KW_endtask),
                (MODULE_DECL, KW_endmodule),
            ] {
                if let Some(outer) = root.descendant(enclosing) {
                    assert!(closes_with(&outer, keyword), "{source}\n{}", dump(&root));
                }
            }
            assert_eq!(root.text(), source);
        }
    }
    // After a statement that was reported, the token adds no diagnostic:
    // the statement keeps its one, at its own mistake.
    let source = "module m;\n  initial begin\n    x = ;\n    +\n    y = 2;\n  end\nendmodule\n";
    let parse = parse(source);
    let rendered = parse.render("t.v");
    let diagnostics = parse.diagnostics();
    assert_eq!(diagnostics.len(), 1, "{rendered}");
    let (line, column) = position(source, "= ;");
    let span = parse.line_index().span(source, diagnostics[0].range.start);
    assert_eq!((span.line, span.column), (line, column + 2), "{rendered}");
    assert_eq!(parse.syntax().text(), source);
}

#[test]
fn a_stray_token_before_a_missing_closer_leaves_both_reported() {
    // The report of the skipped token does not hide a closer that is missing
    // on its own: both are reported, the token first.
    for source in [
        "module m; initial begin x = 1; +\n",
        "module m; function f; x = 1; +\n",
        "module m; task t; x = 1; +\n",
    ] {
        let parse = parse(source);
        let rendered = parse.render("t.v");
        let diagnostics = parse.diagnostics();
        assert_eq!(diagnostics.len(), 2, "{source}\n{rendered}");
        assert_eq!(
            diagnostics[0].message, "expected a statement, found `+`",
            "{rendered}"
        );
        let plus = parse.line_index().span(source, diagnostics[0].range.start);
        assert_eq!(
            (plus.line, plus.column),
            position(source, "+"),
            "{rendered}"
        );
        let closer = parse.line_index().span(source, diagnostics[1].range.start);
        assert_eq!((closer.line, closer.column), (2, 1), "{rendered}");
        assert_eq!(parse.syntax().text(), source);
    }
}

#[test]
fn a_stray_token_the_lexer_reported_is_reported_once() {
    // The lexer reports these before parsing; the recovery adds nothing.
    for source in [
        "module m;\n  initial begin\n    x = 1;\n    \u{a7}\n    y = 2;\n  end\nendmodule\n",
        "module m;\n  initial begin\n    x = 1;\n    \"open\n    y = 2;\n  end\nendmodule\n",
    ] {
        let parse = parse(source);
        let rendered = parse.render("t.v");
        let diagnostics = parse.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{source}\n{rendered}");
        assert!(
            !diagnostics[0].message.starts_with("expected a statement"),
            "{rendered}"
        );
        assert_eq!(parse.syntax().text(), source);
    }
}

#[test]
fn trivia_does_not_repeat_a_stuck_constraint_diagnostic() {
    for gap in ["", "   ", " /* gap */ "] {
        let source = format!("class C; rand int x; constraint c {{{gap}endmodule}} endclass");
        let parse = iapyx_syntax::parse_systemverilog(&source);
        assert_eq!(parse.syntax().text(), source);
        assert_eq!(
            parse
                .diagnostics()
                .iter()
                .filter(
                    |diagnostic| diagnostic.message == "expected an expression, found `endmodule`"
                )
                .count(),
            1,
            "{}",
            parse.render("t.sv")
        );
    }
}

#[test]
fn body_item_recovery_reports_the_token_once_with_or_without_attributes() {
    // Without a name, `package` and `primitive` do not start descriptions.
    // The module's item loop still retries them after reading the attribute.
    for (language, attributed, token) in [
        (
            Language::SystemVerilog,
            "module a;\n(* keep *) package ; endpackage\nendmodule",
            "package",
        ),
        (
            Language::SystemVerilog,
            "package p;\n(* keep *) endgenerate\nendpackage",
            "endgenerate",
        ),
        (
            Language::SystemVerilog,
            "(* keep *) extern int y;",
            "extern",
        ),
        (
            Language::Verilog2005,
            "module a;\n(* keep *) primitive ; endprimitive\nendmodule",
            "primitive",
        ),
    ] {
        let plain = attributed.replace("(* keep *) ", "");
        for source in [attributed, &plain] {
            let parsed = language.parse(source);
            let start = TextSize::of(source.find(token).unwrap());
            let messages: Vec<_> = parsed
                .diagnostics()
                .iter()
                .filter(|diagnostic| diagnostic.range.start == start)
                .map(|diagnostic| diagnostic.message.as_str())
                .collect();
            assert_eq!(
                messages,
                [format!("expected a module item, found `{token}`")],
                "{source}"
            );
            assert_eq!(parsed.syntax().text(), source);
        }
    }
}

#[test]
fn body_item_recovery_preserves_the_missing_semicolon_diagnostic() {
    for source in [
        "module a;\nwire w endgenerate\nendmodule",
        "package p;\nint w endgenerate\nendpackage",
    ] {
        let parsed = Language::SystemVerilog.parse(source);
        let [diagnostic] = parsed.diagnostics() else {
            panic!("{source}\n{}", parsed.render("t.sv"));
        };
        assert_eq!(diagnostic.message, "expected `;`, found `endgenerate`");
        assert_eq!(
            diagnostic.range,
            TextRange::at(source.find("endgenerate").unwrap(), "endgenerate".len())
        );
        assert_eq!(parsed.syntax().text(), source);
    }
}

#[test]
fn a_modport_without_its_port_list_is_reported_once() {
    for (open, close) in [
        ("module a;", "endmodule"),
        ("package p;", "endpackage"),
        ("interface i;", "endinterface"),
    ] {
        // The white space before the `;` is not the token reported.
        for declaration in ["modport m;", "(* keep *) modport m;", "modport m ;"] {
            let source = format!("{open}\n{declaration}\n{close}");
            let parsed = Language::SystemVerilog.parse(&source);
            let [diagnostic] = parsed.diagnostics() else {
                panic!("{source}\n{}", parsed.render("t.sv"));
            };
            assert_eq!(diagnostic.message, "expected `(`, found `;`", "{source}");
            let semicolon = open.len() + "\n".len() + declaration.len() - ";".len();
            assert_eq!(diagnostic.range, TextRange::at(semicolon, 1), "{source}");
            assert_eq!(parsed.syntax().text(), source);
        }
    }
}

#[test]
fn a_token_no_item_reads_is_reported_once_after_a_good_item_of_a_module_body() {
    // Each pair differs only in the white space before the offending
    // token, which the recovery's error node emits before it skips.
    for token in ["+", "#", "?", ")", ","] {
        for source in [
            format!("module m;\n  wire w;\n  {token}\nendmodule\n"),
            format!("module m;\n  wire w;{token}\nendmodule\n"),
        ] {
            let parse = parse(&source);
            let (line, column) = position(&source, token);
            assert_eq!(
                parse.render("t.v"),
                format!("t.v:{line}:{column}: error: expected a module item, found `{token}`\n"),
                "{source}"
            );
            assert_eq!(parse.syntax().text(), source);
            // The item before the token and the closer after it are whole,
            // and the token is kept in an error node between them.
            let module =
                ast::ModuleDecl::cast(parse.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
            let items: Vec<Item> = module.items().collect();
            assert!(
                matches!(items.as_slice(), [Item::Net(net)] if net.names()[0].name() == Some("w")),
                "{source}"
            );
            let error = module.syntax().child_node(ERROR).unwrap();
            assert_eq!(error.text(), token, "{source}\n{}", dump(&parse.syntax()));
            assert!(
                module
                    .syntax()
                    .children_with_tokens()
                    .any(|element| element.kind() == KW_endmodule),
                "{source}"
            );
        }
    }
}

#[test]
fn a_skipped_body_token_keeps_its_lexical_diagnostic() {
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let apostrophe_message = match language {
            Language::Verilog2005 => "expected a number base after `'`",
            Language::SystemVerilog => "expected a module item, found `'`",
        };
        for (token, message) in [
            ("§", "a character no token starts with"),
            ("\"unfinished", "unterminated string literal"),
            ("'", apostrophe_message),
        ] {
            let prefix = "module m; wire w; ";
            let source = format!("{prefix}{token}\nendmodule");
            let parsed = language.parse(&source);
            let [diagnostic] = parsed.diagnostics() else {
                panic!("{language:?}: {source}\n{}", parsed.render("test.v"));
            };
            assert_eq!(diagnostic.message, message);
            assert_eq!(diagnostic.range, TextRange::at(prefix.len(), token.len()));
            assert_eq!(parsed.syntax().text(), source);
        }
    }
}

#[test]
fn a_lexical_error_is_a_diagnostic_and_the_text_is_kept() {
    let parsed = parse("module m; /* never closed\nendmodule\n");
    assert!(parsed.diagnostics()[0].message.contains("unterminated"));
    assert!(parsed.render("t.v").starts_with("t.v:1:11: error: "));
    assert_eq!(
        parsed.syntax().text(),
        "module m; /* never closed\nendmodule\n"
    );
    let parsed = parse("module m; initial $display(\"oops);\nendmodule");
    assert!(!parsed.diagnostics().is_empty());
    assert_eq!(
        parsed.diagnostics()[0].range,
        TextRange::new(27.into(), 34.into())
    );
    assert!(parsed.diagnostics()[0].message.contains("unterminated"));
}

#[test]
fn a_primitive_with_a_list_of_port_names_and_separate_declarations_parses() {
    let source = "\
primitive p (q, a, b);
  output q;
  input a, b;
  reg q;
  initial q = 1'b0;
  table
    0 0 : ? : 0;
  endtable
endprimitive
";
    let parse = ok(source);
    let primitive = ast::UdpDecl::cast(parse.syntax().child_node(UDP_DECL).unwrap()).unwrap();
    assert_eq!(primitive.name(), Some("p"));
    assert_eq!(primitive.ports().count(), 3);
    assert!(primitive.initial().is_some());
    assert_eq!(primitive.entries().count(), 1);
    assert_eq!(parse.syntax().text(), source);
    // Only SystemVerilog allows a label after `endprimitive` (A.5.1).
    let labeled = format!("{source}: p");
    assert!(!Language::Verilog2005.parse(&labeled).is_ok());
    let parsed = Language::SystemVerilog.parse(&labeled);
    assert!(parsed.is_ok(), "{}", parsed.render("test.sv"));
    let primitive = ast::UdpDecl::cast(parsed.syntax().child_node(UDP_DECL).unwrap()).unwrap();
    let ports: Vec<_> = primitive
        .listed_ports()
        .map(|n| n.text().to_owned())
        .collect();
    assert_eq!(ports, ["q", "a", "b"]);
    // `output reg` in the declaration, an attribute before one, and an
    // escaped identifier in the list.
    ok("primitive p (\\q$ , a); output reg \\q$ ; (* k *) input a; table 0 : 0; endtable endprimitive");
}

#[test]
fn pullup_and_pulldown_take_one_strength_and_other_gates_need_two() {
    ok("module m; wire w; pullup (supply1) p1 (w); pulldown (weak0) p2 (w); endmodule");
    ok("module m; wire w; pullup (pull0, pull1) p1 (w); pullup p2 (w); endmodule");
    let parse = parse("module m; wire a, b, y; and (strong0) g (y, a, b); endmodule");
    assert!(!parse.diagnostics().is_empty());
}

#[test]
fn a_configuration_use_clause_takes_a_library_and_the_config_suffix() {
    ok("config c; design lib.top; instance top.sub use lib.mycell; endconfig");
    ok("config c; design lib.top; cell mycell use other; endconfig");
    ok("config c; design lib.top; cell mycell use lib.other:config; endconfig");
    // `cell` is a keyword (Annex B), so it is not a cell identifier.
    assert!(
        !parse("config c; design lib.top; cell x use lib.cell; endconfig")
            .diagnostics()
            .is_empty()
    );
}

#[test]
fn an_attribute_instance_does_not_rename_the_configuration_it_precedes() {
    let source = "(* keep *) (* full_case *) config cfg;\n  design top;\nendconfig";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{language:?}:\n{}", parsed.render("test.v"));
        let config =
            ast::ConfigDecl::cast(parsed.syntax().child_node(CONFIG_DECL).unwrap()).unwrap();
        assert_eq!(config.name(), Some("cfg"), "{language:?}");
        assert_eq!(config.clauses().count(), 1, "{language:?}");
    }
}

/// What a configuration declares and overrides, and how it ends: its local
/// parameters, the parameter overrides of its use clauses and its label.
fn configuration_parts(config: &ast::ConfigDecl) -> (Vec<String>, Vec<String>, Option<&str>) {
    let localparams = config
        .localparams()
        .map(|param| param.text().to_owned())
        .collect();
    let overrides = config
        .clauses()
        .filter_map(|clause| clause.child_node(CONFIG_USE))
        .filter_map(|use_clause| use_clause.child_node(CONFIG_PARAM_LIST))
        .flat_map(|list| ast::ConfigParam::from_list(&list))
        .map(|param| param.text().to_owned())
        .collect();
    (localparams, overrides, config.end_label())
}

#[test]
fn a_configuration_declares_local_parameters_overrides_parameters_and_ends_with_its_name() {
    // IEEE 1800 A.1.5: `{ local_parameter_declaration ; }` before the design
    // statement, `use [library .] cell named_parameter_assignment { , ... }
    // [: config]` and `endconfig [ : config_identifier ]`.
    let source = concat!(
        "config cfg;\n",
        "  localparam P = 4, Q = P + 1;\n",
        "  localparam int R = 2;\n",
        "  localparam type T = logic [R-1:0];\n",
        "  design lib.top;\n",
        "  default liblist lib;\n",
        "  instance top.sub use lib.mycell.W(P), .X(3);\n",
        "  cell mycell use lib.other.N():config;\n",
        "  instance top.u use other.Y(R);\n",
        "endconfig : cfg\n",
    );
    let parsed = iapyx_syntax::parse_systemverilog(source);
    assert!(parsed.is_ok(), "{}", parsed.render("test.sv"));
    let config = ast::ConfigDecl::cast(parsed.syntax().child_node(CONFIG_DECL).unwrap()).unwrap();
    assert_eq!(config.clauses().count(), 5);
    assert_eq!(config.name(), Some("cfg"));
    let (localparams, overrides, label) = configuration_parts(&config);
    assert_eq!(
        localparams,
        [
            "localparam P = 4, Q = P + 1;",
            "localparam int R = 2;",
            "localparam type T = logic [R-1:0];",
        ]
    );
    assert_eq!(overrides, [".W(P)", ".X(3)", ".N()", ".Y(R)"]);
    assert_eq!(label, Some("cfg"));
    // A `.` that a named parameter assignment follows does not continue the cell.
    let cells: Vec<String> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == CONFIG_USE)
        .filter_map(|use_clause| use_clause.child_node(CELL_REF))
        .map(|cell| cell.text().to_owned())
        .collect();
    assert_eq!(cells, ["lib.mycell", "lib.other", "other"]);
    // Each override names a parameter and gives its value, or none.
    let values: Vec<(Option<String>, Option<String>)> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == CONFIG_PARAM)
        .filter_map(ast::ConfigParam::cast)
        .map(|param| {
            (
                param.name().map(str::to_owned),
                param.value().map(|value| value.text().to_owned()),
            )
        })
        .collect();
    assert_eq!(
        values,
        [
            (Some("W".to_owned()), Some("P".to_owned())),
            (Some("X".to_owned()), Some("3".to_owned())),
            (Some("N".to_owned()), None),
            (Some("Y".to_owned()), Some("R".to_owned())),
        ]
    );
    assert_eq!(parsed.syntax().text(), source);
    // A use clause may override parameters and name no cell, and the label
    // may be omitted; an omitted label is not the configuration's name.
    let bare = iapyx_syntax::parse_systemverilog(
        "config c; design top; instance top.a use .W(4); endconfig",
    );
    assert!(bare.is_ok(), "{}", bare.render("test.sv"));
    let config = ast::ConfigDecl::cast(bare.syntax().child_node(CONFIG_DECL).unwrap()).unwrap();
    assert_eq!(
        configuration_parts(&config),
        (Vec::new(), vec![".W(4)".to_owned()], None)
    );
    // A configuration that names itself nowhere has no name: the label
    // after `endconfig` is not one.
    let unnamed = iapyx_syntax::parse_systemverilog("config ;\n  design top;\nendconfig : c\n");
    let config = ast::ConfigDecl::cast(unnamed.syntax().child_node(CONFIG_DECL).unwrap()).unwrap();
    assert_eq!((config.name(), config.end_label()), (None, Some("c")));
    // A local parameter comes before the design statement only.
    for unread in [
        "config c;\n  design top;\n  localparam P = 4;\nendconfig\n",
        "config c;\n  design top;\n  parameter P = 4;\nendconfig\n",
        "config c;\n  design top;\n  instance top.a use lib.m(W = 4);\nendconfig\n",
        "config c;\n  design top;\n  instance top.a use lib.m(.W(4));\nendconfig\n",
        "config c;\n  design top;\n  instance top.a use lib.m.W(4), ;\nendconfig\n",
        "config c;\n  design top;\n  localparam P = 4\nendconfig\n",
        "config c;\n  design top;\n  localparam;\nendconfig\n",
    ] {
        let parsed = iapyx_syntax::parse_systemverilog(unread);
        assert!(!parsed.diagnostics().is_empty(), "{unread}");
        assert_eq!(parsed.syntax().text(), unread, "round trip of {unread:?}");
        let config = parsed
            .syntax()
            .child_node(CONFIG_DECL)
            .expect("the configuration closes where it does");
        assert!(closes_with(&config, KW_endconfig), "{unread}");
    }
}

#[test]
fn a_use_clause_of_ieee_1364_takes_no_parameter_list() {
    // IEEE 1364-2005 §13.3.1.6, Syntax 13-9 and A.1.5: `use [library .] cell
    // [: config]` ends there. It has no parameter override, no local
    // parameter in a configuration and no label.
    ok("config c; design lib.top; instance top.sub use lib.mycell; endconfig");
    ok("config c; design lib.top; cell mycell use lib.other:config; endconfig");
    for unread in [
        "config c; design lib.top; instance top.sub use lib.mycell(W = 4); endconfig",
        "config c; design lib.top; instance top.sub use lib.mycell:config(W = 4); endconfig",
        "config c; design lib.top; instance top.sub use lib.mycell.W(4); endconfig",
        "config c; design lib.top; instance top.sub use lib.mycell(); endconfig",
        "config c; design lib.top; localparam P = 4; endconfig",
        "config c; design top; endconfig : c",
    ] {
        let parsed = parse(unread);
        assert!(!parsed.diagnostics().is_empty(), "{unread}");
    }
}

#[test]
fn an_entry_of_a_named_parameter_list_without_its_dot_is_reported() {
    // IEEE 1800 A.1.5: each entry is `. name ( [value] )`. A bare name after
    // a comma is reported, and the next rule of the configuration is read.
    let source = concat!(
        "config c;\n",
        "  design top;\n",
        "  instance top.a use leaf.W(4), X;\n",
        "  instance top.b use leaf.W(5);\n",
        "endconfig\n",
    );
    let parsed = iapyx_syntax::parse_systemverilog(source);
    assert_eq!(
        parsed.diagnostics().len(),
        1,
        "{}",
        parsed.render("test.sv")
    );
    assert!(
        parsed.render("test.sv").contains("test.sv:3:"),
        "{}",
        parsed.render("test.sv")
    );
    assert_eq!(parsed.syntax().text(), source);
    let config = ast::ConfigDecl::cast(parsed.syntax().child_node(CONFIG_DECL).unwrap()).unwrap();
    assert_eq!(config.clauses().count(), 3);
    let (_, overrides, _) = configuration_parts(&config);
    assert!(overrides.contains(&".W(5)".to_owned()), "{overrides:?}");
}

#[test]
fn an_unterminated_attribute_instance_does_not_panic() {
    for source in [
        "module m;\n  wire w;\nendmodule\n(* keep\n",
        "(* keep *\nmodule m; endmodule\n",
        "(* full_case\nmodule m;\n  wire w;\nendmodule\n",
        "(*",
        "(* a *) (*",
    ] {
        let parsed = parse(source);
        assert_eq!(parsed.syntax().text(), source, "round trip of {source:?}");
    }
}

/// The texts of expression nodes, each read through the typed view.
fn expression_texts(nodes: impl IntoIterator<Item = SyntaxNode>) -> Vec<String> {
    nodes
        .into_iter()
        .map(|node| {
            ast::expr_of(node.clone())
                .unwrap_or_else(|| panic!("{} is no expression", node.text()))
                .text()
                .to_owned()
        })
        .collect()
}

#[test]
fn an_attribute_instance_after_an_operator_is_read_and_dropped() {
    // `expression` takes an attribute instance after a unary operator and
    // after a binary operator, and `conditional_expression` after its `?`
    // (Annex A.8). The instance stays in the tree beside its operator, and
    // the operand is read through it.
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parsed = language.parse(concat!(
            "module m;\n",
            "  reg a, b, c, d;\n",
            "  initial begin\n",
            "    a = b + (* k *) c;\n",
            "    a = !(* k *) b;\n",
            "    a = b ? (* k *) c : d;\n",
            "  end\n",
            "endmodule\n",
        ));
        assert!(parsed.is_ok(), "{language:?}:\n{}", parsed.render("test.v"));
        let first = |kind| {
            parsed
                .syntax()
                .descendant(kind)
                .unwrap_or_else(|| panic!("no {kind:?} in {language:?}"))
        };
        let binary = ast::BinaryExpr::cast(first(BINARY_EXPR)).unwrap();
        assert_eq!(binary.lhs().unwrap().text(), "b", "{language:?}");
        assert_eq!(binary.rhs().unwrap().text(), "c", "{language:?}");
        assert_eq!(
            binary.syntax().child_node(ATTRIBUTE).unwrap().text(),
            "(* k *)"
        );
        let unary = ast::UnaryExpr::cast(first(UNARY_EXPR)).unwrap();
        assert_eq!(unary.op(), Some("!"), "{language:?}");
        assert_eq!(unary.operand().unwrap().text(), "b", "{language:?}");
        assert_eq!(
            unary.syntax().child_node(ATTRIBUTE).unwrap().text(),
            "(* k *)"
        );
        let conditional = ast::ConditionalExpr::cast(first(CONDITIONAL_EXPR)).unwrap();
        assert_eq!(conditional.condition().unwrap().text(), "b", "{language:?}");
        assert_eq!(conditional.then_expr().unwrap().text(), "c", "{language:?}");
        assert_eq!(conditional.else_expr().unwrap().text(), "d", "{language:?}");
        assert_eq!(
            conditional.syntax().child_node(ATTRIBUTE).unwrap().text(),
            "(* k *)"
        );
        // A chain of operators each takes one, and the operands keep their order.
        let parsed = language.parse(concat!(
            "module m;\n",
            "  reg [3:0] a, b, c;\n",
            "  initial a = b + (* k1 *) (* k2 *) c * (* k3 *) -(* k4 *) c;\n",
            "endmodule\n",
        ));
        assert!(parsed.is_ok(), "{language:?}:\n{}", parsed.render("test.v"));
        let sum = ast::BinaryExpr::cast(parsed.syntax().descendant(BINARY_EXPR).unwrap()).unwrap();
        assert_eq!(sum.op(), Some("+"), "{language:?}");
        assert_eq!(sum.lhs().unwrap().text(), "b");
        let product = ast::BinaryExpr::cast(sum.rhs().unwrap()).unwrap();
        assert_eq!(product.op(), Some("*"), "{language:?}");
        assert_eq!(product.lhs().unwrap().text(), "c");
        let negation = ast::UnaryExpr::cast(product.rhs().unwrap()).unwrap();
        assert_eq!(negation.op(), Some("-"), "{language:?}");
        assert_eq!(negation.operand().unwrap().text(), "c");
    }
}

#[test]
fn a_binary_operator_is_read_past_a_string_literal_on_its_left() {
    // A string literal is a primary (IEEE 1364-2005 A.8.4; IEEE 1800-2017
    // A.8.4), and it stands in the tree as a token of the operator's node,
    // beside the operator, where every other operand is a node. The
    // operator is the token that is not the literal, on either side of it.
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        for (expression, op, kind) in [
            (r#"v + "a""#, "+", PLUS),
            (r#""a" + v"#, "+", PLUS),
            (r#""abc" == v"#, "==", EQ2),
            (r#""abc" < v"#, "<", LT),
            (r#""a" && v"#, "&&", AND2),
            (r#""a" - "b""#, "-", DASH),
            (r#""a" * (* k *) v"#, "*", STAR),
            (r#""a"/* c */|v"#, "|", PIPE),
        ] {
            let parsed = language.parse(&format!(
                "module m;\n  reg [23:0] v, y;\n  initial y = {expression};\nendmodule\n"
            ));
            assert!(parsed.is_ok(), "{language:?}:\n{}", parsed.render("test.v"));
            let binary =
                ast::BinaryExpr::cast(parsed.syntax().descendant(BINARY_EXPR).unwrap()).unwrap();
            assert_eq!(binary.syntax().text(), expression, "{language:?}");
            assert_eq!(binary.op(), Some(op), "{language:?}: {expression}");
            let token = binary.op_token().unwrap();
            assert_eq!(token.kind(), kind, "{language:?}: {expression}");
            assert_eq!(token.text(), op, "{language:?}: {expression}");
        }
        // Each operator of a chain that starts at a literal.
        let parsed = language.parse(concat!(
            "module m;\n",
            "  reg [23:0] v, w, y;\n",
            "  initial y = \"a\" - v + w;\n",
            "endmodule\n",
        ));
        assert!(parsed.is_ok(), "{language:?}:\n{}", parsed.render("test.v"));
        let sum = ast::BinaryExpr::cast(parsed.syntax().descendant(BINARY_EXPR).unwrap()).unwrap();
        assert_eq!(sum.syntax().text(), "\"a\" - v + w", "{language:?}");
        assert_eq!(sum.op(), Some("+"), "{language:?}");
        let difference = ast::BinaryExpr::cast(sum.lhs().unwrap()).unwrap();
        assert_eq!(difference.syntax().text(), "\"a\" - v", "{language:?}");
        assert_eq!(difference.op(), Some("-"), "{language:?}");
    }
}

#[test]
fn a_call_takes_an_attribute_instance_before_its_argument_list() {
    // `hierarchical_identifier [ attribute_instance ] ( list_of_arguments )`
    // of IEEE 1800 (A.8.2), which Icarus Verilog 13.0 reads in its
    // Verilog-2005 mode as well.
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parsed = language
            .parse("module m; reg a, b; initial a = f (* k1 *) (* k2 = 1 *) (b); endmodule");
        assert!(parsed.is_ok(), "{language:?}:\n{}", parsed.render("test.v"));
        let call = ast::Call::cast(parsed.syntax().descendant(CALL).unwrap()).unwrap();
        assert_eq!(call.callee().unwrap().text(), "f", "{language:?}");
        let arguments: Vec<String> = call
            .args()
            .unwrap()
            .exprs()
            .map(|expr| expr.text().to_owned())
            .collect();
        assert_eq!(arguments, ["b"], "{language:?}");
        let instances: Vec<String> = call
            .syntax()
            .child_nodes(ATTRIBUTE)
            .map(|node| node.text().to_owned())
            .collect();
        assert_eq!(instances, ["(* k1 *)", "(* k2 = 1 *)"], "{language:?}");
        // An argument takes one before it: an iapyx extension, since an
        // ordered argument is an expression (A.8.3); Icarus Verilog 13.0
        // rejects it and Verilator 5.054 accepts it.
        let parsed = language
            .parse("module m; reg a, b, c; initial a = f((* k1 *) b, (* k2 *) c); endmodule");
        assert!(parsed.is_ok(), "{language:?}:\n{}", parsed.render("test.v"));
        let call = ast::Call::cast(parsed.syntax().descendant(CALL).unwrap()).unwrap();
        let arguments: Vec<String> = call
            .args()
            .unwrap()
            .exprs()
            .map(|expr| expr.text().to_owned())
            .collect();
        assert_eq!(arguments, ["b", "c"], "{language:?}");
        // A system task takes none.
        let system = "module m; reg b; initial $display (* k *) (b); endmodule";
        assert!(!language.parse(system).is_ok(), "{language:?}: {system}");
        // A task called as a statement takes one in IEEE 1800 only
        // (A.6.9, A.8.2); Icarus Verilog 13.0 rejects it in 2012 mode.
        let task = "module m; task t(input a); endtask initial t (* k *) (1); endmodule";
        let parsed = language.parse(task);
        assert_eq!(
            parsed.is_ok(),
            language == Language::SystemVerilog,
            "{language:?}:\n{}",
            parsed.render("test.v")
        );
    }
}

#[test]
fn an_attribute_instance_after_a_binary_operator_of_a_constraint_is_read() {
    let source = "class c; rand bit a, b; constraint k { a <-> (* k *) b; if (a -> (* k *) b) a; if (a <-> (* k *) b) a; } endclass";
    let parsed = Language::SystemVerilog.parse(source);
    assert!(parsed.is_ok(), "{}", parsed.render("test.sv"));
}

#[test]
fn a_misplaced_attribute_instance_keeps_a_unary_operand() {
    let parsed = Language::Verilog2005
        .parse("module m; reg b, c; reg [3:0] r; initial r = {(* k *) -b, c}; endmodule");
    assert_eq!(parsed.diagnostics().len(), 1, "{}", parsed.render("test.v"));
    assert!(parsed.syntax().descendant(UNARY_EXPR).is_some());
}

#[test]
fn an_attribute_instance_before_an_operand_is_reported_and_the_operand_kept() {
    // Nowhere else does `expression` take one. Icarus Verilog 13.0 rejects
    // each form here and Verilator 5.054 accepts it; the instance is
    // reported once at its `(`, and the operand after it is read whole.
    const MESSAGE: &str = "an attribute instance may stand before an operand only after a unary operator, a binary operator or the `?` of a conditional";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let reported = |source: &str| {
            let parsed = language.parse(source);
            let [diagnostic] = parsed.diagnostics() else {
                panic!(
                    "{language:?}: one diagnostic for {source}:\n{}",
                    parsed.render("test.v")
                )
            };
            assert_eq!(diagnostic.message, MESSAGE, "{language:?}: {source}");
            assert_eq!(parsed.syntax().text_at(diagnostic.range), "(");
            assert_eq!(parsed.syntax().text(), source, "the round trip");
            parsed
        };
        let parsed = reported("module m; reg a, b, c; initial a = {(* k *) b, c}; endmodule");
        let concat = ast::Concat::cast(parsed.syntax().descendant(CONCAT).unwrap()).unwrap();
        assert_eq!(
            expression_texts(concat.operands()),
            ["b", "c"],
            "{language:?}"
        );
        let parsed = reported("module m; reg a, b; initial a = {2{(* k *) b}}; endmodule");
        let replication =
            ast::Replication::cast(parsed.syntax().descendant(REPLICATION).unwrap()).unwrap();
        assert_eq!(expression_texts([replication.count().unwrap()]), ["2"]);
        assert_eq!(
            expression_texts(replication.operand().unwrap().operands()),
            ["b"],
            "{language:?}"
        );
        let parsed = reported("module m; reg a, b; initial a = (* k *) b; endmodule");
        let assign =
            ast::BlockingAssign::cast(parsed.syntax().descendant(BLOCKING_ASSIGN).unwrap())
                .unwrap();
        assert_eq!(
            expression_texts([assign.value().unwrap()]),
            ["b"],
            "{language:?}"
        );
        let parsed = reported("module m; reg a, b, c; initial a = ((* k *) b) + c; endmodule");
        let sum = ast::BinaryExpr::cast(parsed.syntax().descendant(BINARY_EXPR).unwrap()).unwrap();
        let parenthesis = ast::ParenExpr::cast(sum.lhs().unwrap()).unwrap();
        assert_eq!(expression_texts([parenthesis.inner().unwrap()]), ["b"]);
        let parsed = reported("module m; reg [3:0] a, b; initial a = b[(* k *) 0]; endmodule");
        let select = parsed.syntax().descendant(SELECT).unwrap();
        assert_eq!(expression_texts(ast::exprs(&select)), ["0"], "{language:?}");
        let parsed = reported("module m; reg a, b, c, d; initial a = b ? c : (* k *) d; endmodule");
        let conditional =
            ast::ConditionalExpr::cast(parsed.syntax().descendant(CONDITIONAL_EXPR).unwrap())
                .unwrap();
        assert_eq!(expression_texts([conditional.else_expr().unwrap()]), ["d"]);
    }
}

/// An attribute instance before a declaration at the start of a task, a
/// function or a named block belongs to that declaration: the body port
/// takes one (IEEE 1364-2005 A.2.6 `tf_input_declaration`, A.2.7
/// `tf_output_declaration` and `tf_inout_declaration`), and so does each
/// `block_item_declaration` (A.2.8). Icarus Verilog 13.0 (`-g2005`,
/// `-g2012`) reports a syntax error at each instance below and Verilator
/// 5.054 reads each, so the grammar decides. The instance is kept inside
/// the `BLOCK_ITEM` of its declaration, and one before the first statement
/// of a body stays with the statement (A.6.4).
#[test]
fn an_attribute_instance_before_a_declaration_of_a_body_belongs_to_the_declaration() {
    let parsed = ok(concat!(
        "module m;\n",
        "  function [15:0] f;\n",
        "    (* keep *) input [7:0] a;\n",
        "    (* keep *) (* full_case *) reg [7:0] x;\n",
        "    (* note *) x = a;\n",
        "    f = x;\n",
        "  endfunction\n",
        "  task t;\n",
        "    (* keep *) input [7:0] a;\n",
        "    (* keep *) output [7:0] y;\n",
        "    (* keep *) integer i;\n",
        "    begin : b\n",
        "      (* keep *) reg [7:0] x;\n",
        "      (* keep *) event e;\n",
        "      (* keep *) parameter P = 1;\n",
        "      (* keep *) localparam L = 2;\n",
        "      (* note *) x = a;\n",
        "    end\n",
        "    y = x;\n",
        "  endtask\n",
        "endmodule\n",
    ));
    // For each item at the start of a body, the nodes it is made of: the
    // attribute instances, then its declaration.
    let opening = |items: Vec<SyntaxNode>| -> Vec<Vec<String>> {
        items
            .iter()
            .map(|item| {
                item.children()
                    .map(|child| child.text().to_owned())
                    .collect()
            })
            .collect()
    };
    let function =
        ast::FunctionDecl::cast(parsed.syntax().descendant(FUNCTION_DECL).unwrap()).unwrap();
    assert_eq!(
        opening(function.items().collect()),
        [
            vec!["(* keep *)", "input [7:0] a"],
            vec!["(* keep *)", "(* full_case *)", "reg [7:0] x;"],
        ]
    );
    let statements: Vec<Stmt> = function.statements().collect();
    let texts: Vec<&str> = statements.iter().map(|stmt| stmt.text()).collect();
    assert_eq!(texts, ["(* note *) x = a;", "f = x;"]);
    assert_eq!(
        statements[0].syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* note *)"
    );
    assert!(statements[1].syntax().child_node(ATTRIBUTE).is_none());

    let task = ast::TaskDecl::cast(parsed.syntax().descendant(TASK_DECL).unwrap()).unwrap();
    assert_eq!(
        opening(task.items().collect()),
        [
            vec!["(* keep *)", "input [7:0] a"],
            vec!["(* keep *)", "output [7:0] y"],
            vec!["(* keep *)", "integer i;"],
        ]
    );
    let statements: Vec<Stmt> = task.statements().collect();
    assert_eq!(statements.len(), 2);
    assert_eq!(statements[1].text(), "y = x;");
    let StmtKind::Seq(block) = statements[0].kind() else {
        panic!("the body is a named block, {}", statements[0].text())
    };
    assert_eq!(block.name(), Some("b"));
    assert_eq!(
        opening(block.items().collect()),
        [
            vec!["(* keep *)", "reg [7:0] x;"],
            vec!["(* keep *)", "event e;"],
            vec!["(* keep *)", "parameter P = 1;"],
            vec!["(* keep *)", "localparam L = 2;"],
        ]
    );
    let statements: Vec<Stmt> = block.statements().collect();
    assert_eq!(statements.len(), 1);
    assert_eq!(statements[0].text(), "(* note *) x = a;");
    assert_eq!(
        statements[0].syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* note *)"
    );
}

#[test]
fn a_backslash_ending_a_string_at_the_end_of_the_file_round_trips() {
    for source in [
        "\"\\",
        "module m; initial $display(\"abc\\",
        "module m; initial $display(\"abc\\\n",
    ] {
        let lexed = lex(source);
        let end = lexed.tokens.last().map(|token| token.range.end);
        assert_eq!(end, Some((source.len() as u32).into()), "lex of {source:?}");
        let parsed = parse(source);
        assert!(!parsed.diagnostics().is_empty());
        assert_eq!(parsed.syntax().text(), source, "round trip of {source:?}");
    }
}

#[test]
fn a_deeply_nested_expression_is_reported_not_a_crash() {
    let depth = 5_000;
    let source = format!(
        "module m; assign x = {}1{}; endmodule",
        "(".repeat(depth),
        ")".repeat(depth)
    );
    let parse = parse(&source);
    assert!(!parse.is_ok());
    assert!(parse.diagnostics()[0].message.contains("deeply"));
    assert_eq!(parse.syntax().text(), source);
}

/// A module with `open`×50 000, an operand, then `close`×50 000 in a
/// continuous assignment, followed by a second module.
fn deep_assign(open: &str, close: &str) -> String {
    let n = 50_000;
    format!(
        "module m; assign w = {}a{}; endmodule\nmodule n; endmodule\n",
        open.repeat(n),
        close.repeat(n)
    )
}

#[test]
fn a_deep_chain_of_bitwise_not_is_reported_not_a_crash() {
    assert_nesting_reported(parse, deep_assign("~", ""));
}

#[test]
fn a_deep_chain_of_logical_not_is_reported_not_a_crash() {
    assert_nesting_reported(parse, deep_assign("!", ""));
}

#[test]
fn a_deep_chain_of_negation_is_reported_not_a_crash() {
    assert_nesting_reported(parse, deep_assign("-", ""));
}

#[test]
fn a_deep_chain_of_reduction_xor_is_reported_not_a_crash() {
    assert_nesting_reported(parse, deep_assign("^", ""));
}

#[test]
fn deeply_nested_concatenations_are_reported_not_a_crash() {
    assert_nesting_reported(parse, deep_assign("{", "}"));
}

#[test]
fn deeply_nested_replications_are_reported_not_a_crash() {
    assert_nesting_reported(parse, deep_assign("{2", "}"));
}

#[test]
fn deeply_nested_statements_are_reported_not_a_crash() {
    let n = 50_000;
    let wrap = |open: &str, body: &str, close: &str| {
        format!(
            "module m; reg a, b; initial {}{body}{} endmodule\nmodule n; endmodule\n",
            open.repeat(n),
            close.repeat(n)
        )
    };
    assert_nesting_reported(parse, wrap("begin ", "b = 1;", " end"));
    assert_nesting_reported(parse, wrap("if (a) ", "b = 1;", ""));
    assert_nesting_reported(parse, wrap("fork ", "b = 1;", " join"));
    assert_nesting_reported(parse, wrap("case (a) 1: ", "b = 1;", " endcase"));
}

#[test]
fn deeply_nested_generate_blocks_are_reported_not_a_crash() {
    let n = 50_000;
    let source = format!(
        "module m; genvar i; generate if (1) {}x{} endgenerate endmodule\nmodule n; endmodule\n",
        "begin ".repeat(n),
        " end".repeat(n)
    );
    assert_nesting_reported(parse, source);
}

#[test]
fn nesting_below_the_limit_still_parses() {
    let n = 100;
    let source = format!(
        "module m; reg b; initial {}b = 1;{} endmodule\n",
        "begin ".repeat(n),
        " end".repeat(n)
    );
    assert!(parse(&source).is_ok());
}

/// A module assigning `a op a op … a` with `n` operators, so `n` + 1 operands,
/// in one continuous assignment. Same-precedence operators are
/// left-associative (§5.1), so the chain is one `BINARY_EXPR` per operator,
/// each nested in the next: valid input the depth guard never sees, because
/// the parser reads a chain iteratively.
fn long_chain(op: &str, n: usize) -> String {
    let mut source = String::from("module m; assign w = a");
    for _ in 0..n {
        source.push_str(op);
        source.push('a');
    }
    source.push_str("; endmodule\n");
    source
}

/// The levels between the root and the chain, so a tree over
/// `long_chain(op, n)` is `n` + `CHAIN_WRAPPERS` deep.
const CHAIN_WRAPPERS: usize = 8;

/// Parses `source` on a thread with a `stack`-byte stack, returns what `check`
/// makes of the `Parse`, and drops the `Parse` on that thread: a tree walker
/// that recursed once per level aborted the process there.
fn parse_on_stack<T: Send + 'static>(
    source: String,
    stack: usize,
    check: impl FnOnce(&iapyx_syntax::Parse) -> T + Send + 'static,
) -> T {
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let parse = parse(&source);
            let checked = check(&parse);
            drop(parse);
            checked
        })
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn a_long_valid_binary_chain_drops_on_a_small_stack() {
    // The tree is as deep as the chain is long, and the `Parse` is dropped on
    // the 1 MiB thread: a `GreenNode` drop that recursed once per level
    // aborted the process with a stack overflow there.
    let n = 50_000;
    for op in [" + ", "&&"] {
        parse_on_stack(long_chain(op, n), 1 << 20, move |parse| {
            assert!(
                parse.is_ok(),
                "unexpected diagnostics:\n{}",
                parse.render("test.v")
            );
            let root = parse.syntax();
            assert_eq!(root.text(), parse.source());
            let chains = root
                .descendants()
                .filter(|node| node.kind() == BINARY_EXPR)
                .count();
            assert_eq!(chains, n, "one BINARY_EXPR per operator");
            assert_eq!(tree_depth(&root), n + CHAIN_WRAPPERS);
        });
    }
}

#[test]
fn a_cursor_into_a_deep_chain_outlives_the_parse() {
    // A cursor holds its own `Arc` to its green node, so dropping the tree
    // releases the levels above that node and stops at it; the cursor keeps
    // the rest alive, and drops it once it is the last owner.
    let n = 50_000;
    let innermost = parse_on_stack(long_chain(" + ", n), 1 << 20, |parse| {
        parse
            .syntax()
            .descendants()
            .filter(|node| node.kind() == BINARY_EXPR)
            .last()
            .unwrap()
    });
    assert_eq!(innermost.text(), "a + a");
    assert!(innermost.child_nodes(BINARY_EXPR).next().is_none());
    drop(innermost);
}

#[test]
fn a_green_node_shared_by_two_parents_is_released_once() {
    let leaf = std::sync::Arc::new(GreenNode::new(BINARY_EXPR, Vec::new()));
    let parent = || {
        GreenElement::Node(std::sync::Arc::new(GreenNode::new(
            MODULE_DECL,
            vec![GreenElement::Node(std::sync::Arc::clone(&leaf))],
        )))
    };
    let root = GreenNode::new(SOURCE_FILE, vec![parent(), parent()]);
    assert_eq!(std::sync::Arc::strong_count(&leaf), 3);
    drop(root);
    assert_eq!(std::sync::Arc::strong_count(&leaf), 1);
}

#[test]
fn a_deep_tree_dumps_without_recursing_per_level() {
    // `dump` indents two spaces per level, so its text grows with the square
    // of the depth: 2 000 terms make 28 MB, small enough to hold, on a stack
    // small enough that a walk recursing once per level overflows it.
    let n = 2_000;
    parse_on_stack(long_chain(" + ", n), 1 << 16, |parse| {
        let root = parse.syntax();
        let dumped = dump(&root);
        let elements = 1 + root.descendants().count() + root.descendant_tokens().count();
        assert_eq!(dumped.lines().count(), elements, "one line per element");
        let debugged = format!("{:?}", parse);
        assert!(
            debugged.contains(&dumped),
            "Debug for Parse embeds the dump"
        );
    });
}

/// A `BINARY_EXPR` nested `n` deep around one `IDENT` token, built directly
/// with `green::TreeBuilder`: a tree of any depth, without parsing it.
fn deep_green_tree(n: usize) -> TreeBuilder {
    let mut builder = TreeBuilder::new();
    for _ in 0..n {
        builder.start(BINARY_EXPR);
    }
    builder.token(IDENT, TextSize::from(1));
    for _ in 0..n {
        builder.finish();
    }
    builder
}

#[test]
fn a_deep_green_node_debugs_on_a_small_stack() {
    // The `TreeBuilder`, the `GreenNode` it finishes and the `GreenElement`
    // holding it are formatted and dropped on the 1 MiB thread: a `Debug`
    // that recursed once per level, as the derived one did, aborted the
    // process with a stack overflow there.
    let n = 50_000;
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            let level = "Node(GreenNode { kind: BINARY_EXPR, text_len: 1, children: [";
            let builder = deep_green_tree(n);
            let built = format!("{:?}", builder);
            assert!(built.starts_with("TreeBuilder { parents: [], children: [Node(GreenNode {"));
            assert_eq!(built.matches(level).count(), n, "every level is an element of the builder");

            let tree = builder.finish_tree();
            let debugged = format!("{:?}", tree);
            assert!(debugged.starts_with("GreenNode { kind: BINARY_EXPR, text_len: 1, children: ["));
            assert_eq!(debugged.matches(level).count(), n - 1, "every level but the root");
            assert_eq!(debugged.matches("Token(GreenToken { kind: IDENT, len: 1 })").count(), 1);
            assert_eq!(debugged.matches("offsets: [0, 1]").count(), n);
            assert!(debugged.ends_with("] }"));

            let element = GreenElement::Node(std::sync::Arc::clone(&tree));
            assert!(format!("{:?}", element).starts_with("Node(GreenNode {"));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_green_node_debugs_in_the_layout_a_derived_impl_prints() {
    // The walk is iterative, but the output of a public type is unchanged.
    let mut builder = TreeBuilder::new();
    builder.start(BINARY_EXPR);
    builder.start(BINARY_EXPR);
    builder.token(IDENT, TextSize::from(1));
    builder.finish();
    builder.token(WHITESPACE, TextSize::from(1));
    builder.start(BINARY_EXPR);
    builder.finish();
    builder.finish();
    let tree = builder.finish_tree();
    let expected = "GreenNode { kind: BINARY_EXPR, text_len: 2, children: [Node(GreenNode { kind: BINARY_EXPR, text_len: 1, children: [Token(GreenToken { kind: IDENT, len: 1 })], offsets: [0, 1] }), Token(GreenToken { kind: WHITESPACE, len: 1 }), Node(GreenNode { kind: BINARY_EXPR, text_len: 0, children: [], offsets: [0] })], offsets: [0, 1, 2, 2] }";
    assert_eq!(format!("{:?}", tree), expected);
    assert_eq!(
        format!("{:#?}", tree),
        expected,
        "the alternate form is the same line"
    );
}

#[test]
fn a_file_that_round_trips_is_lossless_even_where_it_does_not_parse() {
    let source = "module m; assign a = b + (* x *) ); wire ] [ ; endmodule\n\"unterminated";
    let parse = parse(source);
    assert_eq!(parse.syntax().text(), source);
    let error_nodes = ast::SourceFile::cast(parse.syntax())
        .unwrap()
        .all_errors()
        .count();
    assert!(error_nodes >= 1);
}

#[test]
fn a_parenthesised_min_typ_max_and_a_conditional_are_told_apart() {
    let parse = ok(
        "module m; assign a = (1 ? 2 : 3); assign b = c[(1:2:3)]; wire #(x ? y : z) w; endmodule",
    );
    let conditionals = parse
        .syntax()
        .descendants()
        .filter(|n| n.kind() == CONDITIONAL_EXPR)
        .count();
    assert_eq!(conditionals, 2);
    assert_eq!(
        parse.syntax().descendant(MIN_TYP_MAX).unwrap().text(),
        "1:2:3"
    );
}

/// The texts of every `CONDITIONAL_EXPR` nested directly in the first one.
fn nested_conditionals(source: &str) -> (String, Vec<String>) {
    let parse = ok(source);
    let outer = parse.syntax().descendant(CONDITIONAL_EXPR).unwrap();
    let nested = outer
        .child_nodes(CONDITIONAL_EXPR)
        .map(|n| n.text().to_string())
        .collect();
    (outer.text().to_string(), nested)
}

#[test]
fn the_conditional_operator_is_right_associative() {
    // §5.1.13: `a ? b : c ? d : e` is `a ? b : (c ? d : e)`.
    let (outer, nested) = nested_conditionals(
        "module m; wire a, b, c, d, e, y; assign y = a ? b : c ? d : e; endmodule",
    );
    assert_eq!(outer, "a ? b : c ? d : e");
    assert_eq!(nested, ["c ? d : e"]);

    // A longer chain nests all the way down the false branch.
    let (_, nested) =
        nested_conditionals("module m; wire y; assign y = a ? 1 : b ? 2 : c ? 3 : 4; endmodule");
    assert_eq!(nested, ["b ? 2 : c ? 3 : 4"]);

    // Nesting in the true branch is the other direction, and a different tree.
    let (outer, nested) =
        nested_conditionals("module m; wire y; assign y = a ? b ? c : d : e; endmodule");
    assert_eq!(outer, "a ? b ? c : d : e");
    assert_eq!(nested, ["b ? c : d"]);

    // The chain parses in the other places an expression stands.
    ok("module m; reg r; always @* begin if (a ? b : c ? d : e) r = 1; case (1) 1: r = a ? b : c ? d : e; endcase end endmodule");
}

#[test]
fn a_block_comment_spanning_lines_on_a_directive_line_stays_in_the_directive() {
    for directive in [
        "`timescale 1ns/1ps",
        "`include \"a.v\"",
        "`ifdef A",
        "`define FOO 1",
    ] {
        // Code may follow the closing `*/` on its line or on the next.
        for tail in ["\n", " "] {
            let source = format!("{directive} /* note\nmore */{tail}module m; endmodule\n");
            let parse = parse(&source);
            assert!(parse.is_ok(), "{directive}: {}", parse.render("test.v"));
            assert_eq!(parse.syntax().text(), source);
            // A module that silently vanishes passes the two checks above.
            // A `define body continues after its comment, so it swallows the
            // same-line tail by design (the macro's text, not source).
            if !(directive.starts_with("`define") && tail == " ") {
                assert_eq!(
                    parse.syntax().child_nodes(MODULE_DECL).count(),
                    1,
                    "{directive} {tail:?}"
                );
            }
        }
    }
}

#[test]
fn a_single_line_block_comment_on_a_directive_line_does_not_swallow_the_code_after_it() {
    let source = "`timescale 1ns/1ps /* a */ module m; endmodule module n; endmodule\n";
    let parse = parse(source);
    assert!(parse.is_ok(), "{}", parse.render("test.v"));
    assert_eq!(parse.syntax().text(), source);
    assert_eq!(parse.syntax().child_nodes(MODULE_DECL).count(), 2);
}

#[test]
fn an_unterminated_block_comment_on_a_directive_line_is_reported() {
    for source in [
        "`timescale 1ns/1ps /* note\nmodule m; endmodule\n",
        "`include \"a.v\" /* note\n",
        "`define FOO 1 /* note\nmodule m; endmodule\n",
    ] {
        let parse = parse(source);
        assert_eq!(parse.syntax().text(), source);
        assert_eq!(parse.diagnostics().len(), 1, "{source:?}");
        assert!(
            parse
                .render("test.v")
                .contains("unterminated block comment"),
            "{source:?}"
        );
    }
}

#[test]
fn an_empty_file_and_a_comment_only_file_parse_clean() {
    assert!(ok("").is_ok());
    assert!(ok("// just a comment\n").is_ok());
    assert_eq!(ok("// just a comment\n").syntax().child_node(COMMENT), None);
}

#[test]
fn expressions_as_typed_values() {
    let parse = ok("module m; assign a = \"text\"; endmodule");
    let argument = parse.syntax().descendant(ARG_LIST);
    assert!(argument.is_none());
    let source = "module m; initial $display(\"text\", 1'b0, x[3]); endmodule";
    let parse = ok(source);
    let call = ast::Call::cast(parse.syntax().descendant(CALL).unwrap()).unwrap();
    let args: Vec<Expr> = call
        .args()
        .unwrap()
        .args()
        .filter_map(|arg| arg.expr())
        .collect();
    assert_eq!(args.len(), 3);
    assert_eq!(args[0].string().unwrap().text(), "\"text\"");
    assert!(args[0].node().is_none());
    assert!(matches!(args[1], Expr::Node(ast::ExprKind::Number(_))));
    assert!(matches!(args[2], Expr::Node(ast::ExprKind::Path(_))));
}

// Differentially checked against `iverilog -g2005` (Icarus Verilog 13.0):
// each source below compiles there with exit 0.

#[test]
fn a_module_instance_array_parses_with_and_without_a_parameter_override() {
    for source in [
        "module top; wire [7:0] d, q; DFF u_reg[7:0] (.D(d), .Q(q), .CK(clk)); endmodule",
        "module top; DFF #() u_reg[7:0] (.D(d), .Q(q)); endmodule",
        "module top; and g[3:0] (y, a, b); endmodule",
    ] {
        let parse = ok(source);
        assert_eq!(parse.syntax().text(), source);
        assert!(dump(&parse.syntax()).contains("INSTANCE"), "{source}");
    }
}

#[test]
fn a_typed_declaration_with_an_unpacked_range_is_still_a_declaration() {
    for source in [
        "module m; logic b [3:0]; endmodule",
        "module m; logic b [3:0][1:0], c; endmodule",
    ] {
        let parse = ok(source);
        assert!(dump(&parse.syntax()).contains("VAR_DECL"), "{source}");
    }
}

/// The arguments of a system timing check by position (A.7.5.1): a null one
/// is there without a node, the one after a last comma too, and an event
/// gives its edge, its signal and its condition apart. An argument after the
/// events may be a `min:typ:max`, which A.7.5.2 gives a condition, an offset
/// and the remain-active flag; the limits read it too, as Icarus Verilog 13.0
/// and Verilator 5.054 do.
#[test]
fn the_arguments_of_a_timing_check_are_read_by_position() {
    let source = concat!(
        "module m(input d, clk, en); reg n; wire dc, dd;\n",
        "  specify\n",
        "    $setuphold(posedge clk &&& en, edge [01, x1] d, 0:0:0, 1:2:3, n, , en ? 1 : 0, dc, dd);\n",
        "    $nochange(negedge clk, d, -1:0:1, (1:2:3), );\n",
        "    $width(posedge clk, 1 /* , */ , /* none */ );\n",
        "    $setup();\n",
        "  endspecify\n",
        "endmodule\n",
    );
    let parsed = ok(source);
    assert_eq!(parsed.syntax().text(), source);
    let checks: Vec<ast::TimingCheck> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::TimingCheck::cast)
        .collect();
    let values = |check: &ast::TimingCheck| -> Vec<Option<String>> {
        check
            .args()
            .expect("a closed list")
            .iter()
            .map(|arg| Some(arg.as_ref()?.value()?.text().to_owned()))
            .collect()
    };
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(checks[0].name(), Some("$setuphold"));
    assert_eq!(
        values(&checks[0]),
        [
            some("clk"),
            some("d"),
            some("0:0:0"),
            some("1:2:3"),
            some("n"),
            None,
            some("en ? 1 : 0"),
            some("dc"),
            some("dd"),
        ]
    );
    let events = checks[0].args().unwrap();
    let (reference, data) = (events[0].as_ref().unwrap(), events[1].as_ref().unwrap());
    assert_eq!(reference.edge(), Some("posedge"));
    assert_eq!(reference.condition().unwrap().text(), "en");
    assert!(reference.edge_specifier().is_none());
    assert_eq!((data.edge(), data.condition()), (None, None));
    assert_eq!(data.edge_specifier().unwrap().descriptors().count(), 2);
    assert_eq!(
        values(&checks[1]),
        [
            some("clk"),
            some("d"),
            some("-1:0:1"),
            some("(1:2:3)"),
            None
        ]
    );
    assert_eq!(values(&checks[2]), [some("clk"), some("1"), None]);
    assert!(values(&checks[3]).is_empty());

    // A list without its end is the parser's to report, and has no arguments.
    let broken = parse("module m; specify $setup(d, posedge clk; endspecify endmodule");
    assert!(!broken.is_ok());
    let check = broken
        .syntax()
        .descendants()
        .find_map(ast::TimingCheck::cast)
        .expect("a timing check");
    assert!(check.args().is_none());
}

/// The threshold of `$width` and the event-based flag of `$timeskew` and
/// `$fullskew` are each a `constant_expression` (A.7.5.2), so a `min:typ:max`
/// there takes parentheses; the remain-active flag takes one without them. A
/// bare one is one error at its first `:`, and the check after it is read.
#[test]
fn a_threshold_and_an_event_based_flag_take_a_triple_in_parentheses_alone() {
    let program = |check: &str| {
        format!(
            "module m(input d, clk);\n  specify\n    {check};\n    $hold(posedge clk, d, 1);\n  \
             endspecify\nendmodule\n"
        )
    };
    for (check, place, value) in [
        ("$width(posedge clk, 1, (0:1:1))", 2, "(0:1:1)"),
        ("$width(posedge clk, 1:2:3, 1 ? 0 : 1)", 2, "1 ? 0 : 1"),
        ("$timeskew(posedge clk, d, 1, , (0:1:1), 1)", 4, "(0:1:1)"),
        ("$timeskew(posedge clk, d, 1, , 1, 0:1:1)", 5, "0:1:1"),
        (
            "$fullskew(posedge clk, d, 1, 1, , (0:1:1), 1)",
            5,
            "(0:1:1)",
        ),
        ("$fullskew(posedge clk, d, 1, 1, , 1, 0:1:1)", 6, "0:1:1"),
    ] {
        let parsed = ok(&program(check));
        let found = parsed
            .syntax()
            .descendants()
            .find_map(ast::TimingCheck::cast)
            .expect("a timing check");
        let args = found.args().expect("a closed list");
        let written = args[place].as_ref().expect("an argument").value();
        assert_eq!(written.expect("a value").text(), value, "{check}");
    }
    for (check, what) in [
        (
            "$width(posedge clk, 1, 0@:1:1)",
            "the threshold of `$width`",
        ),
        (
            "$timeskew(posedge clk, d, 1, , 0@:1:1, 1)",
            "the event-based flag of `$timeskew`",
        ),
        (
            "$fullskew(posedge clk, d, 1, 1, , 0@:1:1, 1)",
            "the event-based flag of `$fullskew`",
        ),
    ] {
        let source = program(&check.replace('@', ""));
        let parsed = parse(&source);
        assert_eq!(parsed.syntax().text(), source);
        let [error] = parsed.diagnostics() else {
            panic!("{check}: {:?}", parsed.diagnostics())
        };
        let at = source.find("$").unwrap() + check.find('@').unwrap();
        assert_eq!(error.range.start.as_usize(), at, "{check}");
        assert_eq!(
            error.message,
            format!("{what} is one expression: a `min:typ:max` there takes parentheses, `(1:2:3)`")
        );
        let checks = parsed
            .syntax()
            .descendants()
            .filter_map(ast::TimingCheck::cast);
        assert_eq!(checks.count(), 2, "{check}");
    }
}

/// The notifier of a timing check is a `variable_identifier` and a delayed
/// signal a `terminal_identifier` (A.7.5.2), so neither takes a
/// `min:typ:max`: a bare one is one error at its first `:` in either
/// language, and the check after it is read.
#[test]
fn a_notifier_and_a_delayed_signal_of_a_timing_check_take_no_triple() {
    let notifier = |check: &str| {
        format!("the notifier of `{check}` is the name of a variable and takes no `min:typ:max`")
    };
    let delayed = |check: &str| {
        format!("a delayed signal of `{check}` is the name of a signal and takes no `min:typ:max`")
    };
    for (check, message) in [
        ("$setup(d, posedge clk, 1, n@:2:3)", notifier("$setup")),
        ("$hold(posedge clk, d, 1, n@:2:3)", notifier("$hold")),
        (
            "$setuphold(posedge clk, d, 1, 1, n@:2:3)",
            notifier("$setuphold"),
        ),
        (
            "$recovery(posedge clk, d, 1, n@:2:3)",
            notifier("$recovery"),
        ),
        ("$removal(posedge clk, d, 1, n@:2:3)", notifier("$removal")),
        ("$recrem(posedge clk, d, 1, 1, n@:2:3)", notifier("$recrem")),
        ("$skew(posedge clk, d, 1, n@:2:3)", notifier("$skew")),
        (
            "$timeskew(posedge clk, d, 1, n@:2:3, 1, 0)",
            notifier("$timeskew"),
        ),
        (
            "$fullskew(posedge clk, d, 1, 1, n@:2:3)",
            notifier("$fullskew"),
        ),
        ("$period(posedge clk, 1, n@:2:3)", notifier("$period")),
        ("$width(posedge clk, 1, 0, n@:2:3)", notifier("$width")),
        (
            "$nochange(posedge clk, d, 0, 0, n@:2:3)",
            notifier("$nochange"),
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, , , , w@:2:3, w)",
            delayed("$setuphold"),
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, , , , w, w@:2:3)",
            delayed("$setuphold"),
        ),
        (
            "$recrem(posedge clk, d, 1, 1, , , , w@:2:3, w)",
            delayed("$recrem"),
        ),
        (
            "$recrem(posedge clk, d, 1, 1, , , , w, w@:2:3)",
            delayed("$recrem"),
        ),
        (
            "$setup(d, posedge clk, 1, n, 1@:2:3)",
            "argument 5 of `$setup` takes no `min:typ:max`".to_owned(),
        ),
    ] {
        let source = format!(
            "module m(input d, clk);\n  specify\n    {};\n    $hold(posedge clk, d, 1);\n  \
             endspecify\nendmodule\n",
            check.replace('@', "")
        );
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let parsed = language.parse(&source);
            assert_eq!(parsed.syntax().text(), source);
            let [error] = parsed.diagnostics() else {
                panic!("{check}: {:?}", parsed.diagnostics())
            };
            let at = source.find('$').unwrap() + check.find('@').unwrap();
            assert_eq!(error.range.start.as_usize(), at, "{check}");
            assert_eq!(error.message, message);
            let checks: Vec<_> = parsed
                .syntax()
                .descendants()
                .filter_map(ast::TimingCheck::cast)
                .collect();
            assert_eq!(checks.len(), 2, "{check}");
            assert_eq!(checks[1].name(), Some("$hold"));
            assert!(checks[1].is_terminated(), "{check}");
        }
    }
    // A limit, an offset, a condition and a remain-active flag take one.
    for check in [
        "$setup(d, posedge clk, 1:2:3, n)",
        "$nochange(posedge clk, d, 0:1:2, 0:1:2, n)",
        "$recrem(posedge clk, d, 1:2:3, 1:2:3, n, 0:1:1, 0:1:1, w, w)",
        "$fullskew(posedge clk, d, 1:2:3, 1:2:3, n, 1, 0:1:1)",
    ] {
        ok(&format!(
            "module m(input d, clk);\n  specify {check}; endspecify\nendmodule\n"
        ));
    }
}

/// A timing check has the delimiters of its own: a parenthesis of an
/// expression at either end of its arguments does not stand for one of the
/// list, and the `;` is the one after it.
#[test]
fn a_timing_check_is_closed_by_its_own_delimiters() {
    for (check, args, terminated) in [
        ("$setup((d), posedge clk, (1));", true, true),
        ("$setup(d, posedge clk, (1);", false, true),
        ("$setup d, posedge clk, (1));", false, true),
        ("$setup(d, posedge clk, 1)", true, false),
    ] {
        let parsed = parse(&format!(
            "module m; specify {check} $hold(posedge clk, d, 1); endspecify endmodule"
        ));
        assert_eq!(parsed.is_ok(), args && terminated, "{check}");
        let checks: Vec<ast::TimingCheck> = parsed
            .syntax()
            .descendants()
            .filter_map(ast::TimingCheck::cast)
            .collect();
        assert_eq!(checks.len(), 2, "{check}");
        assert_eq!(checks[0].args().is_some(), args, "{check}");
        assert_eq!(checks[0].is_terminated(), terminated, "{check}");
        assert!(checks[1].args().is_some() && checks[1].is_terminated());
    }
}

#[test]
fn pulse_style_and_show_cancelled_declarations_are_specify_items() {
    let source = "module m (input a, output b, output [1:0] c);\n  specify\n    \
        pulsestyle_onevent b;\n    pulsestyle_ondetect b, c[0];\n    showcancelled b;\n    \
        noshowcancelled b, c;\n    (a => b) = 1;\n  endspecify\nendmodule\n";
    let parse = ok(source);
    assert_eq!(parse.syntax().text(), source);
    assert_eq!(dump(&parse.syntax()).matches("PULSE_DECL").count(), 4);
    let module = ast::ModuleDecl::cast(parse.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let specify = module
        .items()
        .find_map(|item| match item {
            Item::Specify(specify) => Some(specify),
            _ => None,
        })
        .expect("a specify block");
    let kinds: Vec<_> = specify.items().map(|item| item.kind()).collect();
    assert_eq!(kinds.len(), 5);
    assert!(
        kinds[..4]
            .iter()
            .all(|k| matches!(k, ast::SpecifyKind::Pulse(_))),
        "{kinds:?}"
    );
    assert!(matches!(kinds[4], ast::SpecifyKind::Path(_)), "{kinds:?}");
    let written: Vec<(String, Vec<(String, bool)>)> = kinds[..4]
        .iter()
        .filter_map(|kind| match kind {
            ast::SpecifyKind::Pulse(decl) => Some((
                decl.keyword()?.to_owned(),
                decl.outputs()
                    .filter_map(|output| {
                        Some((output.name()?.to_owned(), output.select().is_some()))
                    })
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    let list = |keyword: &str, outputs: &[(&str, bool)]| {
        let outputs = outputs
            .iter()
            .map(|(name, select)| ((*name).to_owned(), *select))
            .collect::<Vec<_>>();
        (keyword.to_owned(), outputs)
    };
    assert_eq!(
        written,
        [
            list("pulsestyle_onevent", &[("b", false)]),
            list("pulsestyle_ondetect", &[("b", false), ("c", true)]),
            list("showcancelled", &[("b", false)]),
            list("noshowcancelled", &[("b", false), ("c", false)]),
        ]
    );
}

#[test]
fn an_edge_sensitive_path_takes_the_polarity_operator() {
    for source in [
        "module m (input a, b, c); specify (posedge a => (b +: c)) = (1, 2); endspecify endmodule",
        "module m (input a, b, c); specify (negedge a => (b -: c)) = (1, 2); endspecify endmodule",
        "module m (input a, b, c); specify (posedge a => (b : c)) = (1, 2); endspecify endmodule",
    ] {
        let parse = ok(source);
        assert_eq!(parse.syntax().text(), source);
    }
    // `+ :` is two tokens and Icarus rejects it ("Invalid simple path"):
    // `+:` is one token of the language (A.8.3), so the spaced form is
    // not a polarity operator.
    let spaced =
        "module m (input a, b, c); specify (posedge a => (b + : c)) = (1, 2); endspecify endmodule";
    assert!(!parse(spaced).is_ok());
}

// Differentially checked against `iverilog -g2005` (Icarus Verilog 13.0)
// and Verilator 5.054, the versions `tools/oracle/pins.toml` pins.

#[test]
fn an_edge_sensitive_path_takes_a_parenthesised_list_of_outputs() {
    // Each path below compiles in both references with exit 0, in either
    // spelling of the connection and with or without the edge.
    let source = "module m (input a, output b, output [1:0] c, output [1:0] d);\n  specify\n    \
        (posedge a *> (c, d +: b)) = (1, 2);\n    \
        (posedge a => (c, d -: b)) = (1, 2);\n    \
        (a *> (c, d : b)) = 1;\n    \
        (a, a *> (c[1], d[0] +: b)) = (1, 2);\n    \
        (posedge a *> (c +: b)) = (1, 2);\n  endspecify\nendmodule\n";
    let parse = ok(source);
    assert_eq!(parse.syntax().text(), source);
    let paths: Vec<ast::PathDesc> = parse
        .syntax()
        .descendants()
        .filter_map(ast::PathDesc::cast)
        .collect();
    assert_eq!(paths.len(), 5);
    let inputs = |path: &ast::PathDesc| -> Vec<String> {
        path.inputs()
            .map(|terminal| terminal.name().unwrap().to_string())
            .collect()
    };
    let outputs = |path: &ast::PathDesc| -> Vec<String> {
        path.outputs()
            .map(|terminal| terminal.name().unwrap().to_string())
            .collect()
    };

    let full = &paths[0];
    assert_eq!(full.edge(), Some("posedge"));
    assert!(full.is_full());
    assert_eq!(inputs(full), ["a"]);
    assert_eq!(outputs(full), ["c", "d"]);
    assert_eq!(full.data_source().unwrap().text(), "b");
    assert_eq!(full.data_source_polarity(), Some("+"));

    let parallel = &paths[1];
    assert_eq!(parallel.edge(), Some("posedge"));
    assert!(!parallel.is_full());
    assert_eq!(outputs(parallel), ["c", "d"]);
    assert_eq!(parallel.data_source().unwrap().text(), "b");
    assert_eq!(parallel.data_source_polarity(), Some("-"));

    let no_edge = &paths[2];
    assert_eq!(no_edge.edge(), None);
    assert_eq!(outputs(no_edge), ["c", "d"]);
    assert_eq!(no_edge.data_source().unwrap().text(), "b");
    assert_eq!(no_edge.data_source_polarity(), None);

    let selected: Vec<(Option<String>, Option<String>)> = paths[3]
        .outputs()
        .map(|terminal| {
            (
                terminal.name().map(str::to_string),
                terminal.select().map(|s| s.text().to_string()),
            )
        })
        .collect();
    assert_eq!(inputs(&paths[3]), ["a", "a"]);
    assert_eq!(
        selected,
        [
            (Some("c".to_string()), Some("[1]".to_string())),
            (Some("d".to_string()), Some("[0]".to_string()))
        ]
    );

    assert_eq!(outputs(&paths[4]), ["c"]);
    assert_eq!(paths[4].data_source().unwrap().text(), "b");
    assert_eq!(paths[4].data_source_polarity(), Some("+"));

    // A list of outputs is the edge-sensitive form, which needs its data
    // source. Icarus Verilog 13.0 rejects both paths below ("Invalid
    // simple path"); Verilator 5.054 takes them.
    for source in [
        "module m (input a, output c, output d); specify (a *> (c, d)) = (1, 2); endspecify endmodule",
        "module m (input a, output c, output d); specify (posedge a *> (c, d)) = (1, 2); endspecify endmodule",
    ] {
        let parse = iapyx_syntax::parse(source);
        assert_eq!(parse.diagnostics().len(), 1, "{source}");
        assert!(
            parse
                .render("test.v")
                .contains("expected `:` and a data source"),
            "{source}"
        );
    }
}

#[test]
fn a_state_dependent_path_holds_its_condition_beside_its_declaration() {
    // The `if ( expression )` and the `ifnone` stand before the path
    // declaration, in the specify item (A.7.4), and the polarity operator
    // of a path before its `=>` or `*>` is not the one of its data source.
    let source = "module m (input a, b, output y);\n  specify\n    \
        if (a & b) (a => y) = 1;\n    \
        ifnone (a => y) = 2;\n    \
        (b +=> y) = 3;\n    \
        (b -*> y) = 3;\n    \
        (posedge a *> (y -: b)) = 3;\n  endspecify\nendmodule\n";
    let parse = ok(source);
    let items: Vec<ast::SpecifyItem> = parse
        .syntax()
        .descendants()
        .filter_map(ast::SpecifyItem::cast)
        .collect();
    assert_eq!(items.len(), 5);
    assert!(items
        .iter()
        .all(|item| matches!(item.kind(), ast::SpecifyKind::Path(_))));
    assert_eq!(items[0].condition().unwrap().text(), "a & b");
    assert!(!items[0].is_ifnone());
    assert_eq!(items[1].condition(), None);
    assert!(items[1].is_ifnone());
    assert_eq!(items[1].path_condition().unwrap().text(), "ifnone");
    assert_eq!(items[2].path_condition(), None);
    assert!(!items[2].is_ifnone());

    let paths: Vec<ast::PathDesc> = parse
        .syntax()
        .descendants()
        .filter_map(ast::PathDesc::cast)
        .collect();
    let polarity: Vec<Option<String>> = paths
        .iter()
        .map(|path| path.polarity().map(|token| token.text().to_string()))
        .collect();
    assert_eq!(
        polarity,
        [
            None,
            None,
            Some("+".to_string()),
            Some("-".to_string()),
            None
        ]
    );
    assert_eq!(paths[4].data_source_polarity(), Some("-"));
    assert_eq!(
        paths
            .iter()
            .map(ast::PathDesc::has_parenthesized_destinations)
            .collect::<Vec<_>>(),
        [false, false, false, false, true]
    );
    assert_eq!(paths[3].edge_node(), None);
    assert_eq!(paths[4].edge_node().unwrap().text(), "posedge");
}

#[test]
fn the_delays_of_a_path_are_a_list_with_or_without_parentheses() {
    // A.7.4 `path_delay_value` is a `list_of_path_delay_expressions`, in
    // parentheses or not. A parenthesis at the start opens the list unless
    // it opens the first value alone.
    let source = "module m (input a, b, output y);\n  specify\n    \
        (a => y) = 1;\n    \
        (a => y) = (1);\n    \
        (a => y) = 1, 2;\n    \
        (a => y) = (1, 2, 3);\n    \
        (a => y) = 1:2:3, 4:5:6;\n    \
        (a => y) = (1:2:3, 4:5:6);\n    \
        (a => y) = (1 + 2) * 3, (4);\n    \
        (a => y) = (1:2:3), (4:5:6);\n    \
        (a => y) = (1) ? 2 : 3;\n  endspecify\nendmodule\n";
    let parse = ok(source);
    assert_eq!(parse.syntax().text(), source);
    let delays: Vec<Vec<String>> = parse
        .syntax()
        .descendants()
        .filter_map(ast::PathDecl::cast)
        .map(|path| {
            path.delays()
                .map(|delay| delay.text().to_string())
                .collect()
        })
        .collect();
    let expected: [&[&str]; 9] = [
        &["1"],
        &["1"],
        &["1", "2"],
        &["1", "2", "3"],
        &["1:2:3", "4:5:6"],
        &["1:2:3", "4:5:6"],
        &["(1 + 2) * 3", "(4)"],
        &["(1:2:3)", "(4:5:6)"],
        &["(1) ? 2 : 3"],
    ];
    assert_eq!(delays, expected);

    // A list in parentheses is the whole value: nothing follows it.
    for source in [
        "module m (input a, output y); specify (a => y) = (1, 2), 3; endspecify endmodule",
        "module m (input a, output y); specify (a => y) = ((1, 2)); endspecify endmodule",
        "module m (input a, output y); specify (a => y) = (); endspecify endmodule",
    ] {
        assert!(!iapyx_syntax::parse(source).is_ok(), "{source}");
    }
}

#[test]
fn a_pathpulse_specparam_takes_a_reject_limit_and_an_error_limit() {
    // The first two declarations compile in both references with exit 0.
    // A limit is a `constant_mintypmax_expression` (A.2.4), so the third
    // parses here as Verilator 5.054 takes it; Icarus Verilog 13.0 reports
    // a syntax error for the `min:typ:max` form.
    let source = "module m (input a, output b);\n  specify\n    \
        specparam PATHPULSE$ = (1, 2);\n    \
        specparam PATHPULSE$a$b = (3, 4), PATHPULSE$b$c = (5), tRise = 1:2:3;\n    \
        specparam PATHPULSE$x$y = (1:2:3, 4:5:6);\n    \
        (a => b) = 1;\n  endspecify\nendmodule\n";
    let parse = ok(source);
    assert_eq!(parse.syntax().text(), source);
    let declared: Vec<ast::SpecparamDecl> = parse
        .syntax()
        .descendants()
        .filter_map(ast::SpecparamDecl::cast)
        .collect();
    assert_eq!(declared.len(), 3);
    let assigned: Vec<Vec<ast::SpecparamAssign>> = declared
        .iter()
        .map(|decl| decl.assignments().collect())
        .collect();
    assert_eq!(assigned.iter().map(Vec::len).collect::<Vec<_>>(), [1, 3, 1]);

    let whole = &assigned[0][0];
    assert_eq!(whole.name(), Some("PATHPULSE$"));
    assert_eq!(whole.value(), None);
    let limits = whole.pulse_control().unwrap();
    assert_eq!(limits.reject_limit().unwrap().text(), "1");
    assert_eq!(limits.error_limit().unwrap().text(), "2");

    let between = &assigned[1][0];
    assert_eq!(between.name(), Some("PATHPULSE$a$b"));
    let limits = between.pulse_control().unwrap();
    assert_eq!(limits.reject_limit().unwrap().text(), "3");
    assert_eq!(limits.error_limit().unwrap().text(), "4");

    let reject_only = &assigned[1][1];
    assert_eq!(reject_only.name(), Some("PATHPULSE$b$c"));
    let limits = reject_only.pulse_control().unwrap();
    assert_eq!(limits.reject_limit().unwrap().text(), "5");
    assert_eq!(limits.error_limit(), None);

    let ordinary = &assigned[1][2];
    assert_eq!(ordinary.name(), Some("tRise"));
    assert_eq!(ordinary.pulse_control(), None);
    assert_eq!(ordinary.value().unwrap().text(), "1:2:3");

    let limits = assigned[2][0].pulse_control().unwrap();
    assert_eq!(limits.reject_limit().unwrap().text(), "1:2:3");
    assert_eq!(limits.error_limit().unwrap().text(), "4:5:6");

    // A pulse control is a specparam too outside a specify block.
    ok("module m; specparam PATHPULSE$ = (1, 2); endmodule");
    // Two limits at most, and a list of two only behind `PATHPULSE$`,
    // spelled exactly so: both references reject each of these.
    for source in [
        "module m; specify specparam PATHPULSE$ = (1, 2, 3); endspecify endmodule",
        "module m; specify specparam PATHPULSE$ = (1, ); endspecify endmodule",
        "module m; specify specparam foo = (1, 2); endspecify endmodule",
        "module m; specify specparam pathpulse$ = (1, 2); endspecify endmodule",
    ] {
        assert!(!iapyx_syntax::parse(source).is_ok(), "{source}");
    }
}

/// The ports of a task or a function are those its header lists in
/// parentheses, and those its body declares when the header has no list
/// (IEEE 1800-2017 A.2.6, A.2.7). The body keeps a port declared beside a
/// list as an item.
#[test]
fn the_ports_of_a_subroutine_are_those_of_its_header_or_of_its_body() {
    for (header, ports) in [
        ("(input a, input b)", &["a", "b"][..]),
        ("()", &[]),
        ("", &["c", "d"]),
    ] {
        let parsed = ok(&format!(
            "module m;\n  function f{header}; input c; input d; f = 1; endfunction\n  \
             task t{header}; input c; input d; ; endtask\nendmodule\n"
        ));
        let function =
            ast::FunctionDecl::cast(parsed.syntax().descendant(FUNCTION_DECL).unwrap()).unwrap();
        let task = ast::TaskDecl::cast(parsed.syntax().descendant(TASK_DECL).unwrap()).unwrap();
        let of_function: Vec<_> = function.ports().collect();
        let of_task: Vec<_> = task.ports().collect();
        for found in [of_function, of_task] {
            let names: Vec<_> = found.iter().filter_map(ast::TfPort::name).collect();
            assert_eq!(names, ports, "{header}");
        }
        assert_eq!(function.items().count(), 2, "{header}");
        assert_eq!(task.items().count(), 2, "{header}");
    }
}

/// A port inherits the type of the port before it when it writes nothing
/// before its name but attribute instances (IEEE 1800-2017 §13.3, §23.2.2.3,
/// A.2.7). The name of a subroutine port stands alone in Verilog-2005 and in
/// a declarator in SystemVerilog; a direction, a type, a signing, a range or
/// `var` before it starts a type of its own.
#[test]
fn a_port_that_writes_only_its_name_inherits_the_type_before_it() {
    let subroutine_ports = |parse: fn(&str) -> iapyx_syntax::Parse, text: &str| -> Vec<bool> {
        let parsed = parse(&format!("module m; {text} endmodule"));
        assert!(parsed.is_ok(), "{text}: {}", parsed.render("m.v"));
        parsed
            .syntax()
            .descendants()
            .filter_map(ast::TfPort::cast)
            .map(|port| port.inherits_type())
            .collect()
    };
    for text in [
        "task t(input [7:0] a, b, (* k *) c, (* k *) (* l = 1 *) /* d */ d, output e, integer f); ; endtask",
        "task t; input [7:0] a, b, (* k *) c, (* k *) (* l = 1 *) /* d */ d; output e; input integer f; ; endtask",
    ] {
        for parse in [iapyx_syntax::parse, iapyx_syntax::parse_systemverilog] {
            assert_eq!(
                subroutine_ports(parse, text),
                [false, true, true, true, false, false],
                "{text}"
            );
        }
    }
    assert_eq!(
        subroutine_ports(
            iapyx_syntax::parse_systemverilog,
            "task automatic t(a, b [2], c = 1, var d, T e, signed f, [1:0] g, const ref h, (* k *) byte i); endtask",
        ),
        [true, true, true, false, false, false, false, false, false]
    );

    let header_ports = |parse: fn(&str) -> iapyx_syntax::Parse, ports: &str| -> Vec<bool> {
        let parsed = parse(&format!("module m({ports}); endmodule"));
        assert!(parsed.is_ok(), "{ports}: {}", parsed.render("m.v"));
        parsed
            .syntax()
            .descendants()
            .filter_map(ast::PortDecl::cast)
            .map(|port| port.inherits_type())
            .collect()
    };
    for parse in [iapyx_syntax::parse, iapyx_syntax::parse_systemverilog] {
        assert_eq!(
            header_ports(parse, "input [7:0] a, b, (* k *) c, output d"),
            [false, true, true, false]
        );
    }
    // The names before an interface port are no declarator.
    assert_eq!(
        header_ports(
            iapyx_syntax::parse_systemverilog,
            "bus.slave a, b, interface c, d, input .e(x), wire f, var g, T h, i"
        ),
        [false, true, false, true, false, false, false, false, true]
    );
}

/// Parentheses at the start of the value of a `PATHPULSE$` specparam hold
/// its limits when they are the whole of it (IEEE 1800-2017 A.2.4), and are
/// an operand of the one limit when an operator follows them. Icarus Verilog
/// 13.0 reads `(3 + 1) * 2` under `-gspecify`.
#[test]
fn parentheses_that_start_a_pathpulse_value_may_be_an_operand_of_it() {
    let assigned = |value: &str| {
        let source = format!(
            "module m; specify specparam PATHPULSE$ = {value}, s = 1; endspecify endmodule"
        );
        let parse = ok(&source);
        assert_eq!(parse.syntax().text(), source);
        let decl = parse
            .syntax()
            .descendants()
            .find_map(ast::SpecparamDecl::cast)
            .unwrap();
        assert_eq!(decl.assignments().count(), 2, "{source}");
        decl.assignments().next().unwrap()
    };
    for value in [
        "(3 + 1) * 2",
        "(1:2:3) + 1",
        "(1) ? 2 : 3",
        "(1):(2):(3)",
        "({1'b1, 1'b0}) + 1",
        "(f(1, 2)) - 1",
    ] {
        let assign = assigned(value);
        assert_eq!(assign.pulse_control(), None, "{value}");
        assert_eq!(assign.value().unwrap().text(), value);
    }
    for (value, reject, error) in [
        ("(3 + 1)", "3 + 1", None),
        ("({1'b1, 1'b0})", "{1'b1, 1'b0}", None),
        ("((3 + 1) * 2, 9)", "(3 + 1) * 2", Some("9")),
        ("(1, (3 + 1) * 2)", "1", Some("(3 + 1) * 2")),
    ] {
        let limits = assigned(value).pulse_control().expect(value);
        assert_eq!(limits.reject_limit().unwrap().text(), reject);
        assert_eq!(
            limits.error_limit().map(|limit| limit.text().to_string()),
            error.map(str::to_owned),
            "{value}"
        );
    }
    let list = "module m; specify specparam PATHPULSE$ = (3, 4) + 7; endspecify endmodule";
    assert!(!iapyx_syntax::parse(list).is_ok());
}

#[test]
fn task_and_function_ports_of_verilog_2005_take_a_type_keyword() {
    // IEEE 1364-2005 A.2.7: `input task_port_type list_of_port_identifiers`,
    // and the same with `output` and `inout`, where a `task_port_type` is
    // `integer`, `real`, `realtime` or `time`. Icarus Verilog 13.0 (`-g2005`)
    // and Verilator 5.050 compile each form below with exit 0.
    let type_of = |port: &ast::TfPort| {
        port.syntax()
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| matches!(token.kind(), KW_integer | KW_real | KW_realtime | KW_time))
            .map(|token| token.text().to_string())
    };
    for ty in ["integer", "real", "realtime", "time"] {
        // In the bodies, as items before the statements: a function takes
        // `input` ports (§10.2.1), a task all three directions (§10.1.1).
        let source = format!(
            "module m;\n  function integer f; input {ty} n; f = n; endfunction\n  \
             task t; input {ty} a; output {ty} o; inout {ty} io; a = o; endtask\nendmodule\n"
        );
        let parsed = ok(&source);
        let function =
            ast::FunctionDecl::cast(parsed.syntax().descendant(FUNCTION_DECL).unwrap()).unwrap();
        let ports: Vec<_> = function.ports().collect();
        assert_eq!(ports.len(), 1, "{ty}");
        assert_eq!(ports[0].text(), format!("input {ty} n"));
        assert_eq!(ports[0].name(), Some("n"));
        assert_eq!(ports[0].direction(), Some("input"));
        assert_eq!(type_of(&ports[0]).as_deref(), Some(ty));
        assert_eq!(function.items().count(), 1);
        assert_eq!(function.statements().count(), 1);

        let task = ast::TaskDecl::cast(parsed.syntax().descendant(TASK_DECL).unwrap()).unwrap();
        let ports: Vec<_> = task.ports().collect();
        let texts: Vec<_> = ports.iter().map(|port| port.text().to_string()).collect();
        assert_eq!(
            texts,
            [
                format!("input {ty} a"),
                format!("output {ty} o"),
                format!("inout {ty} io")
            ]
        );
        for (port, direction) in ports.iter().zip(["input", "output", "inout"]) {
            assert_eq!(port.direction(), Some(direction));
            assert_eq!(type_of(port).as_deref(), Some(ty));
        }
        assert_eq!(task.items().count(), 3);
        assert_eq!(task.statements().count(), 1);
    }

    // In the headers, each port with its own direction and type.
    let parsed = ok(concat!(
        "module m;\n",
        "  function integer f(input integer n, input real r);\n",
        "    f = n + r;\n",
        "  endfunction\n",
        "  task automatic t(input time n, output integer o, inout realtime io);\n",
        "    o = n;\n",
        "  endtask\n",
        "endmodule\n",
    ));
    let function =
        ast::FunctionDecl::cast(parsed.syntax().descendant(FUNCTION_DECL).unwrap()).unwrap();
    let ports: Vec<_> = function.ports().collect();
    let texts: Vec<_> = ports.iter().map(|port| port.text().to_string()).collect();
    assert_eq!(texts, ["input integer n", "input real r"]);
    assert_eq!(
        ports.iter().map(&type_of).collect::<Vec<_>>(),
        [Some("integer".to_string()), Some("real".to_string())]
    );
    assert!(function.items().next().is_none());
    assert_eq!(function.statements().count(), 1);
    let task = ast::TaskDecl::cast(parsed.syntax().descendant(TASK_DECL).unwrap()).unwrap();
    let ports: Vec<_> = task.ports().collect();
    let texts: Vec<_> = ports.iter().map(|port| port.text().to_string()).collect();
    assert_eq!(
        texts,
        ["input time n", "output integer o", "inout realtime io"]
    );
    assert_eq!(
        ports
            .iter()
            .map(|port| (port.direction(), port.name()))
            .collect::<Vec<_>>(),
        [
            (Some("input"), Some("n")),
            (Some("output"), Some("o")),
            (Some("inout"), Some("io"))
        ]
    );
    assert!(task.items().next().is_none());
    assert_eq!(task.statements().count(), 1);

    // A declaration of several names (`list_of_port_identifiers`) in a body:
    // each name after the first continues the direction and the type.
    let parsed = ok(concat!(
        "module m;\n",
        "  task t;\n",
        "    input integer a, b;\n",
        "    output real y, z;\n",
        "    begin\n",
        "    end\n",
        "  endtask\n",
        "endmodule\n",
    ));
    let task = ast::TaskDecl::cast(parsed.syntax().descendant(TASK_DECL).unwrap()).unwrap();
    let ports: Vec<_> = task.ports().collect();
    let texts: Vec<_> = ports.iter().map(|port| port.text().to_string()).collect();
    assert_eq!(texts, ["input integer a", "b", "output real y", "z"]);
    assert_eq!(
        ports
            .iter()
            .map(|port| (port.direction(), port.name()))
            .collect::<Vec<_>>(),
        [
            (Some("input"), Some("a")),
            (None, Some("b")),
            (Some("output"), Some("y")),
            (None, Some("z"))
        ]
    );
    assert_eq!(task.items().count(), 2);
    assert_eq!(task.statements().count(), 1);
}

#[test]
fn subroutine_body_ports_can_follow_block_items() {
    let declarations =
        "parameter N = 4; (* keep *) input [N-1:0] a; reg b; input c; event e; input d;";
    for (open, close, statement) in [
        ("function f", "endfunction", "f = a;"),
        ("task t", "endtask", "b = c;"),
    ] {
        let source = format!("module top; {open}; {declarations} {statement} {close} endmodule");
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let parsed = language.parse(&source);
            assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
            let items: Vec<_> = parsed
                .syntax()
                .descendants()
                .filter(|n| n.kind() == BLOCK_ITEM)
                .map(|n| n.child_after_attributes().unwrap().kind())
                .collect();
            assert_eq!(
                items,
                [PARAM_DECL, TF_PORT, VAR_DECL, TF_PORT, EVENT_DECL, TF_PORT]
            );
            let late = source.replace(close, &format!("input late; {close}"));
            assert!(!language.parse(&late).is_ok(), "{late}");
        }
    }
}

/// Whether the last item of the module is `wire tail;`, read whole after an
/// item that was reported.
fn ends_with_tail(parsed: &iapyx_syntax::Parse) -> bool {
    let module = ast::ModuleDecl::cast(parsed.syntax().child_node(MODULE_DECL).unwrap()).unwrap();
    let last = module.items().last();
    matches!(last, Some(Item::Net(net)) if net.names()[0].name() == Some("tail"))
}

/// A delay without parentheses is a `delay_value` (IEEE 1364-2005 A.2.2.3):
/// a number or a name, complete by itself. The operand after it is the value
/// of the assignment, the terminals of the gate or the statement.
#[test]
fn a_bare_delay_ends_before_the_operand_that_follows_it() {
    for (delay, value) in [
        ("#D", "(x & y)"),
        ("#D", "(x)"),
        ("#D", "-x"),
        ("#D", "+x"),
        ("#D", "&x"),
        ("#D", "|x"),
        ("#D", "^x"),
        ("#D", "~^x"),
        ("#D", "{x, y}"),
        ("#D", "x ? y : -x"),
        ("#1", "-x"),
        ("#1", "&x"),
        ("#1", "'b0"),
        ("#8", "'d5"),
        ("#1.5", "-x"),
        ("#`D", "-x"),
        ("#(D)", "-x"),
        ("#(D - x)", "(x)"),
    ] {
        for operator in ["=", "<="] {
            let source = format!("module m; initial q {operator} {delay} {value}; endmodule");
            let parsed = ok(&source);
            assert_eq!(delays(&parsed), [delay], "{source}");
            let root = parsed.syntax();
            let read = match root.descendant(BLOCKING_ASSIGN) {
                Some(node) => ast::BlockingAssign::cast(node).unwrap().value(),
                None => ast::NonblockingAssign::cast(root.descendant(NONBLOCKING_ASSIGN).unwrap())
                    .unwrap()
                    .value(),
            };
            assert_eq!(read.unwrap().text(), value, "{source}");
        }
    }
    // White space between a size and its base changes nothing: the delay is
    // the number before the base.
    let parsed = ok("module m; initial q <= #8'd5; endmodule");
    assert_eq!(delays(&parsed), ["#8"]);

    // The first terminal list of a gate without a name, a concatenation as
    // the target of an assignment, and an event trigger.
    for (source, delay, kind, rest) in [
        ("and #D (o, x, y);", "#D", INSTANCE, "(o, x, y)"),
        ("and #1 (o, x, y);", "#1", INSTANCE, "(o, x, y)"),
        ("and #D g (o, x, y);", "#D", INSTANCE, "g (o, x, y)"),
        ("assign #D {o, z} = x;", "#D", LVALUE, "{o, z}"),
        ("wire #D w = -x;", "#D", DECL_ITEM, "w = -x"),
        ("initial #D {q, r} = 2;", "#D", LVALUE, "{q, r}"),
        ("initial #5 -> e;", "#5", EVENT_TRIGGER, "-> e;"),
        ("initial #D -> e;", "#D", EVENT_TRIGGER, "-> e;"),
    ] {
        let source = format!("module m; {source} endmodule");
        let parsed = ok(&source);
        assert_eq!(delays(&parsed), [delay], "{source}");
        let node = parsed.syntax().descendant(kind).unwrap();
        assert_eq!(node.text(), rest, "{source}");
    }
}

/// The node of a bare delay: an `EXPR` that holds the number, the path or
/// the macro.
#[test]
fn a_bare_delay_holds_one_number_name_or_macro() {
    for (delay, kind) in [
        ("#5", NUMBER),
        ("#1.5", NUMBER),
        ("#D", PATH_EXPR),
        ("#\\d.e ", PATH_EXPR),
        ("#`D", MACRO_ITEM),
        ("#`D(1)", MACRO_ITEM),
    ] {
        for source in [
            format!("module m; initial {delay} q = 1; endmodule"),
            format!("module m; wire {delay} w; endmodule"),
        ] {
            let parsed = ok(&source);
            let root = parsed.syntax();
            let node = root
                .descendant(DELAY_CONTROL)
                .or_else(|| root.descendant(DELAY))
                .unwrap();
            let values: Vec<_> = node.children().collect();
            assert_eq!(values.len(), 1, "{source}");
            assert_eq!(values[0].kind(), EXPR, "{source}");
            let held: Vec<_> = values[0].children().map(|child| child.kind()).collect();
            assert_eq!(held, [kind], "{source}");
        }
    }
}

/// An expression is a delay only in parentheses (IEEE 1364-2005 A.2.2.3,
/// A.6.5). Each form is reported once, at the first token the delay cannot
/// hold, and the items after it are read.
#[test]
fn a_delay_that_is_an_expression_requires_parentheses() {
    let message = "a delay that is an expression requires parentheses";
    // The delay, and where in it the diagnostic stands.
    let refused = [
        ("#x + y", "+"),
        ("#1 + 2", "+"),
        ("#-1", "-"),
        ("#!x", "!"),
        ("#\"a\"", "\"a\""),
        ("#a[0]", "["),
        ("#a[3:0]", "["),
        ("#{x, y}", "{"),
        ("#$time", "$time"),
        ("#x ? 1 : 2", "?"),
        ("#8'd5", "'d"),
        ("#4'b1x", "'b"),
        ("#'d5", "'d"),
        ("#top.t", "."),
        ("#1:2:3", ":"),
    ];
    for (delay, token) in refused {
        for place in [
            "initial @ q = 1;",
            "always @ q = 1;",
            "initial begin @ q = 1; r = 1; end",
            "initial @ ;",
            "wire @ w;",
            "wire @ w = x;",
            "assign @ w = x;",
            "and @ g (o, x, y);",
        ] {
            let item = place.replacen('@', delay, 1);
            let source = format!("module m;\n  {item}\n  wire tail;\nendmodule\n");
            let parsed = parse(&source);
            let (line, column) = position(&source, delay);
            let column = column + 1 + delay[1..].find(token).unwrap() as u32;
            assert_eq!(
                parsed.render("m.v"),
                format!("m.v:{line}:{column}: error: {message}\n"),
                "{item}"
            );
            assert_eq!(parsed.syntax().text(), source);
            assert!(ends_with_tail(&parsed), "{item}");
        }
    }

    // An operator after the delay of an assignment opens the value, so what
    // is reported there is the token after that value, or the token no value
    // starts with.
    for (statement, token, expected) in [
        ("q = #r + b b;", "b;", "expected `;`, found `b`"),
        ("q <= #8'd5 b;", "b;", "expected `;`, found `b`"),
        ("q <= #a[0] b;", "[0]", "expected an expression, found `[`"),
        ("q <= #top.t b;", ".t", "expected an expression, found `.`"),
        ("q <= #-1 b;", "-1", message),
        ("q = #{x, y} b;", "{x", message),
        ("q = #'d5 b;", "'d5", message),
        ("q = #$time b;", "$time", message),
        ("q <= #;", ";", "expected a delay, found `;`"),
    ] {
        let source = format!("module m;\n  initial {statement}\n  wire tail;\nendmodule\n");
        let parsed = parse(&source);
        let column = position(&source, statement).1 + statement.rfind(token).unwrap() as u32;
        let rendered = parsed.render("m.v");
        assert_eq!(
            rendered.lines().next().unwrap(),
            format!("m.v:2:{column}: error: {expected}"),
            "{statement}"
        );
        assert!(ends_with_tail(&parsed), "{statement}");
    }

    // A call is told from the terminals of a gate only by what follows it,
    // so the token after the name is reported as each place reports it.
    for item in [
        "initial #f(2) q = 1;",
        "wire #f(2) w;",
        "assign #f(2) w = x;",
        "and #f(2) g (o, x, y);",
    ] {
        let source = format!("module m;\n  {item}\n  wire tail;\nendmodule\n");
        let parsed = parse(&source);
        assert!(!parsed.is_ok(), "{item}");
        assert_eq!(delays(&parsed)[0], "#f", "{item}");
        assert!(ends_with_tail(&parsed), "{item}");
    }
}

/// An instance of a user-defined primitive takes an optional drive strength
/// and an optional `delay2` before its instances (Annex A
/// `udp_instantiation`; A.2.2.3 `delay2`): a `delay_value` without
/// parentheses, or one or two expressions in parentheses, each possibly a
/// `min:typ:max`. The parser does not know that the name is a primitive's,
/// so a `#( ... )` that is also the text of a module's ordered parameter
/// values is read as those. Only a drive strength before it, which a module
/// instance cannot have, or a `min:typ:max` inside it makes it a delay. The
/// second is ambiguous with an IEEE 1800 ordered parameter value, which may
/// be a `min:typ:max`; the parser resolves it to a delay, and elaboration
/// reports it on an instance of a module. `Instantiation::drive_strength`,
/// `::delay` and `::params` give each.
#[test]
fn a_primitive_instance_reads_its_drive_strength_and_its_delay() {
    // The instantiation, and what it reads as: its drive strength, its
    // delay, its parameter values and its instances.
    for (source, strength, delay, params, instances) in [
        (
            "ud #1 u1 (o, x, y);",
            None,
            Some("#1"),
            None,
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #1.5 u1 (o, x, y);",
            None,
            Some("#1.5"),
            None,
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #d u1 (o, x, y);",
            None,
            Some("#d"),
            None,
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #1 u1 (o, x, y), u2 (o2, x, y);",
            None,
            Some("#1"),
            None,
            &["u1 (o, x, y)", "u2 (o2, x, y)"][..],
        ),
        (
            "ud #1 (o, x, y);",
            None,
            Some("#1"),
            None,
            &["(o, x, y)"][..],
        ),
        (
            "ud #(1:2:3) u1 (o, x, y);",
            None,
            Some("#(1:2:3)"),
            None,
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #(1:2:3, 4:5:6) u1 (o, x, y);",
            None,
            Some("#(1:2:3, 4:5:6)"),
            None,
            &["u1 (o, x, y)"][..],
        ),
        // The text of a module's ordered parameter values, which stays
        // theirs: the parser does not know what the name is.
        (
            "ud #(1) u1 (o, x, y);",
            None,
            None,
            Some("#(1)"),
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #(1, 2) u1 (o, x, y);",
            None,
            None,
            Some("#(1, 2)"),
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #(1, 2, 3) u1 (o, x, y);",
            None,
            None,
            Some("#(1, 2, 3)"),
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #(c ? 1 : 2) u1 (o, x, y);",
            None,
            None,
            Some("#(c ? 1 : 2)"),
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #(c ? a[3:0] : b, d) u1 (o, x, y);",
            None,
            None,
            Some("#(c ? a[3:0] : b, d)"),
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud #(.p(1)) u1 (o, x, y);",
            None,
            None,
            Some("#(.p(1))"),
            &["u1 (o, x, y)"][..],
        ),
        // A drive strength names a primitive, so its `#( ... )` is a delay.
        (
            "ud (strong0, strong1) u1 (o, x, y);",
            Some("(strong0, strong1)"),
            None,
            None,
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud (strong0, strong1) #1 u1 (o, x, y);",
            Some("(strong0, strong1)"),
            Some("#1"),
            None,
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud (pull0, highz1) #(1) u1 (o, x, y);",
            Some("(pull0, highz1)"),
            Some("#(1)"),
            None,
            &["u1 (o, x, y)"][..],
        ),
        (
            "ud (supply0, weak1) #(1, 2) u1 (o, x, y), u2 (o2, x, y);",
            Some("(supply0, weak1)"),
            Some("#(1, 2)"),
            None,
            &["u1 (o, x, y)", "u2 (o2, x, y)"][..],
        ),
        (
            "ud (highz0, supply1) #(1:2:3, 4:5:6) u1 (o, x, y);",
            Some("(highz0, supply1)"),
            Some("#(1:2:3, 4:5:6)"),
            None,
            &["u1 (o, x, y)"][..],
        ),
    ] {
        let parsed = ok(&format!("module m; {source} endmodule"));
        let root = parsed.syntax();
        let instantiation =
            ast::Instantiation::cast(root.descendant(INSTANTIATION).unwrap()).unwrap();
        assert!(!instantiation.is_gate(), "{source}");
        assert_eq!(instantiation.target(), Some("ud"), "{source}");
        let read = (
            instantiation
                .drive_strength()
                .map(|node| node.text().to_string()),
            instantiation
                .delay()
                .map(|delay| delay.syntax().text().to_string()),
            instantiation.params().map(|node| node.text().to_string()),
            instantiation
                .instances()
                .map(|instance| instance.syntax().text().to_string())
                .collect::<Vec<_>>(),
        );
        let expected = (
            strength.map(str::to_string),
            delay.map(str::to_string),
            params.map(str::to_string),
            instances
                .iter()
                .map(|instance| instance.to_string())
                .collect::<Vec<_>>(),
        );
        assert_eq!(read, expected, "{source}");
    }

    // A bare delay holds one `EXPR`, the name, and a parenthesised delay
    // holds its values, each possibly a `min:typ:max`.
    let parsed = ok("module m; ud #d u1 (o, x, y); endmodule");
    let delay = parsed.syntax().descendant(DELAY).unwrap();
    let values: Vec<_> = delay.children().collect();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0].kind(), EXPR);
    let held: Vec<_> = values[0].children().map(|child| child.kind()).collect();
    assert_eq!(held, [PATH_EXPR]);
    let parsed = ok("module m; ud #(1:2:3, 4) u1 (o, x, y); endmodule");
    let delay = parsed.syntax().descendant(DELAY).unwrap();
    assert_eq!(delay.descendant(MIN_TYP_MAX).unwrap().text(), "1:2:3");
    let values: Vec<_> = ast::Delay::cast(delay.clone())
        .unwrap()
        .values()
        .map(|value| value.text().to_string())
        .collect();
    assert_eq!(values, ["1:2:3", "4"]);
}

/// The delay of a primitive instance without parentheses is a `delay_value`
/// (A.2.2.3), as it is for a net, an assignment, a gate and a statement.
/// Any other expression is reported once, at the first token the delay
/// cannot hold, and the item after the instance is still read.
#[test]
fn a_bare_delay_of_a_primitive_instance_that_is_an_expression_requires_parentheses() {
    let message = "a delay that is an expression requires parentheses";
    // The delay, and where in it the diagnostic stands.
    for (delay, token) in [
        ("#d + 1", "+"),
        ("#1 + 1", "+"),
        ("#-1", "-"),
        ("#!d", "!"),
        ("#8'd5", "'d"),
        ("#a[0]", "["),
        ("#1:2:3", ":"),
        ("#top.t", "."),
        ("#$time", "$time"),
        ("#{o, x}", "{"),
    ] {
        for strength in ["", " (strong0, strong1)"] {
            let item = format!("ud{strength} {delay} u1 (o, x, y);");
            let source = format!("module m;\n  {item}\n  wire tail;\nendmodule\n");
            let parsed = parse(&source);
            let (line, column) = position(&source, delay);
            let column = column + 1 + delay[1..].find(token).unwrap() as u32;
            assert_eq!(
                parsed.render("m.v"),
                format!("m.v:{line}:{column}: error: {message}\n"),
                "{item}"
            );
            assert_eq!(parsed.syntax().text(), source);
            assert!(ends_with_tail(&parsed), "{item}");
        }
    }

    // No delay at all before the `;`.
    let item = "ud (strong0, strong1) #;";
    let source = format!("module m;\n  {item}\n  wire tail;\nendmodule\n");
    let parsed = parse(&source);
    let (line, column) = position(&source, "#;");
    assert_eq!(
        parsed.render("m.v"),
        format!(
            "m.v:{line}:{}: error: expected a delay, found `;`\n",
            column + 1
        )
    );
    assert_eq!(parsed.syntax().text(), source);
    assert!(ends_with_tail(&parsed));
}

/// The parameter values an instantiation writes are the `PARAM_VALUE`s of
/// its `#( ... )`, or, once the name is known to take no delay, the bare
/// `#value` when that is a number, which the parser read as a delay. The
/// node holds it as an ordered `PARAM_VALUE` holds its value: an expression
/// child of its own. A name and a time literal are no value, nor is a
/// delay in parentheses or after a drive strength, and a bare delay is none
/// for a gate or a primitive.
#[test]
fn a_bare_delay_is_the_first_parameter_value_of_what_takes_no_delay() {
    for (source, takes_delay, values) in [
        ("sub #5 u1 (a);", false, &["#5"][..]),
        ("sub #1.5 u1 (a);", false, &["#1.5"]),
        ("sub #W u1 (a);", false, &[]),
        ("sub #(5) u1 (a);", false, &["5"]),
        ("sub #(5, .Q(6)) u1 (a);", false, &["5", ".Q(6)"]),
        ("sub #(1:2:3) u1 (a);", false, &[]),
        ("sub (strong0, strong1) #1 u1 (a, b);", false, &[]),
        ("sub (strong0, strong1) #(1) u1 (a, b);", false, &[]),
        ("sub u1 (a);", false, &[]),
        ("sub #5 u1 (a);", true, &[]),
        ("ud #(1) u1 (o, x, y);", true, &["1"]),
    ] {
        let parsed = ok(&format!("module m; {source} endmodule"));
        let root = parsed.syntax();
        let instantiation =
            ast::Instantiation::cast(root.descendant(INSTANTIATION).unwrap()).unwrap();
        let read: Vec<_> = instantiation
            .param_values(takes_delay)
            .iter()
            .map(|value| value.text().to_string())
            .collect();
        assert_eq!(read, values, "{source}");
    }

    // The bare number is held as an ordered value is, as an `EXPR` child
    // of its node.
    let parsed = ok("module m; sub #5 u1 (a); endmodule");
    let root = parsed.syntax();
    let instantiation = ast::Instantiation::cast(root.descendant(INSTANTIATION).unwrap()).unwrap();
    let values = instantiation.param_values(false);
    assert_eq!(values.len(), 1);
    let value = &values[0];
    assert_eq!(value.kind(), DELAY);
    assert_eq!(value.first_token().map(|token| token.kind()), Some(HASH));
    let exprs: Vec<_> = ast::exprs(value)
        .map(|expr| {
            (
                expr.kind(),
                expr.children().next().map(|child| child.kind()),
            )
        })
        .collect();
    assert_eq!(exprs, [(EXPR, Some(NUMBER))]);
    assert_eq!(value.child_node(NAME), None);
    assert!(instantiation.param_values(true).is_empty());

    // What stands without parentheses, and what is a number: a delay in
    // parentheses and a delay after a drive strength, which names a
    // primitive, are not bare.
    for (source, bare, number) in [
        ("sub #5 u1 (a);", Some("#5"), true),
        ("sub #1.5 u1 (a);", Some("#1.5"), true),
        ("sub #W u1 (a);", Some("#W"), false),
        ("sub #(1:2:3) u1 (a);", None, false),
        ("sub (strong0, strong1) #1 u1 (a, b);", None, true),
        ("sub u1 (a);", None, false),
    ] {
        let parsed = ok(&format!("module m; {source} endmodule"));
        let root = parsed.syntax();
        let instantiation =
            ast::Instantiation::cast(root.descendant(INSTANTIATION).unwrap()).unwrap();
        assert_eq!(
            instantiation
                .bare_delay()
                .map(|delay| delay.syntax().text().to_string()),
            bare.map(str::to_owned),
            "{source}"
        );
        assert_eq!(
            instantiation.delay().is_some_and(|delay| delay.is_number()),
            number,
            "{source}"
        );
    }

    // A time literal is a `delay_value` of IEEE 1800 alone, and no value.
    let parsed = iapyx_syntax::parse_systemverilog("module m; sub #1ns u1 (a); endmodule");
    assert!(parsed.is_ok(), "{}", parsed.render("test.sv"));
    let root = parsed.syntax();
    let instantiation = ast::Instantiation::cast(root.descendant(INSTANTIATION).unwrap()).unwrap();
    let bare = instantiation.bare_delay().unwrap();
    assert_eq!(bare.syntax().text(), "#1ns");
    assert!(!bare.is_number());
    assert!(instantiation.param_values(false).is_empty());

    // A gate takes a delay.
    let parsed = ok("module m; and #5 (o, x, y); endmodule");
    let root = parsed.syntax();
    let instantiation = ast::Instantiation::cast(root.descendant(INSTANTIATION).unwrap()).unwrap();
    assert!(instantiation.is_gate());
    assert!(instantiation.param_values(true).is_empty());
}

/// A `udp_instance` takes an `output_terminal` and at least one
/// `input_terminal` (IEEE 1364-2005 A.5.4; IEEE 1800-2017 A.5.4 the same),
/// so an instance of a primitive with fewer than two terminals is not
/// derivable. The parser knows the name for a primitive's only by a drive
/// strength, which a module instance cannot carry, so it counts the
/// terminals only there: fewer than two is reported once, at the `(` of the
/// list, and the item after the instantiation is still read. A `#` alone is
/// no such mark, since it may hold the parameter values of a module,
/// `sub #1 u1 (a);`, so an instantiation without a strength is not counted.
#[test]
fn a_primitive_instance_with_a_drive_strength_and_fewer_than_two_terminals_is_reported() {
    const MESSAGE: &str =
        "an instance of a user-defined primitive takes at least 2 terminals, and has";
    // The terminals of one instance, and how many the report counts: a
    // terminal is an expression, and an empty slot is none. The instance
    // with and without a name, and with and without a delay.
    for (terminals, count) in [("()", 0), ("(o)", 1), ("(, )", 0), ("(o, )", 1)] {
        for (name, delay) in [("u1", ""), ("", ""), ("u1", "#1 "), ("u1", "#(1, 2) ")] {
            let item = format!("p (strong0, strong1) {delay}{name}{terminals};");
            let source = format!("module m;\n  {item}\n  wire tail;\nendmodule\n");
            let (line, column) = position(&source, terminals);
            for language in [Language::Verilog2005, Language::SystemVerilog] {
                let parsed = language.parse(&source);
                assert_eq!(
                    parsed.render("m.v"),
                    format!("m.v:{line}:{column}: error: {MESSAGE} {count}\n"),
                    "{item} ({language:?})"
                );
                assert_eq!(parsed.syntax().text(), source, "{item}");
                assert!(ends_with_tail(&parsed), "{item}");
            }
        }
    }

    // Several instances under the one strength: the first with too few
    // terminals is reported once, and the instances after it are still read.
    for (instances, short, count) in [
        ("u1 (o), u2 (o, i)", "u1 (o)", 1),
        ("u1 (o, i), u2 (o)", "u2 (o)", 1),
        ("u1 (), u2 ()", "u1 ()", 0),
    ] {
        let item = format!("p (strong0, strong1) {instances};");
        let source = format!("module m;\n  {item}\n  wire tail;\nendmodule\n");
        let parsed = parse(&source);
        let (line, column) = position(&source, short);
        let column = column + short.find('(').unwrap() as u32;
        assert_eq!(
            parsed.render("m.v"),
            format!("m.v:{line}:{column}: error: {MESSAGE} {count}\n"),
            "{item}"
        );
        let instantiation =
            ast::Instantiation::cast(parsed.syntax().descendant(INSTANTIATION).unwrap()).unwrap();
        assert_eq!(instantiation.instances().count(), 2, "{item}");
        assert_eq!(parsed.syntax().text(), source, "{item}");
        assert!(ends_with_tail(&parsed), "{item}");
    }

    // Two or more terminals are read, an empty slot among them or not, and
    // nothing is counted without a drive strength: a module instance takes
    // one connection, and its `#` may hold its parameter values.
    for item in [
        "p (strong0, strong1) u1 (o, i);",
        "p (strong0, strong1) (o, i);",
        "p (strong0, strong1) #1 u1 (o, i, i);",
        "p (strong0, strong1) #(1, 2) u1 (o, i), u2 (o2, i);",
        "p (strong0, strong1) u1 (, o, i);",
        "p (strong0, strong1) u1 (o, , i);",
        "sub u1 (a);",
        "sub #1 u1 (a);",
        "sub #(1:2:3) u1 (a);",
        "sub #1 ();",
        "ud #1 u1 (o);",
        "ud #(1:2:3) u1 (o);",
        "pullup (strong1) u1 (o);",
    ] {
        let source = format!("module m; {item} endmodule");
        ok(&source);
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{item}: {}", parsed.render("m.sv"));
    }
}
