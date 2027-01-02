//! The lexer and the parser reading IEEE 1800 SystemVerilog: the keywords
//! and tokens the language adds, the shape of each construct it adds to
//! Verilog-2005 through the typed view, what is reported as not read yet,
//! and what stays Verilog-2005 when the same text is read as that.

mod common;

use common::{assert_nesting_reported, delays, position};
use iapyx_syntax::ast::{
    self, AstNode, CheckerItemKind, Description, Expr, ExprKind, Item, Stmt, StmtKind,
};
use iapyx_syntax::{
    dump, lex, lex_in, parse, parse_systemverilog, Language,
    SyntaxKind::{self, *},
    SyntaxNode,
};
use std::time::Instant;

fn kinds(source: &str, language: Language) -> Vec<SyntaxKind> {
    lex_in(source, language)
        .tokens
        .iter()
        .map(|token| token.kind)
        .filter(|kind| !kind.is_trivia())
        .collect()
}

fn sv_kinds(source: &str) -> Vec<SyntaxKind> {
    kinds(source, Language::SystemVerilog)
}

fn ok(source: &str) -> iapyx_syntax::Parse {
    let parsed = parse_systemverilog(source);
    assert!(
        parsed.is_ok(),
        "unexpected diagnostics:\n{}",
        parsed.render("test.sv")
    );
    assert_eq!(
        parsed.syntax().text(),
        source,
        "the tree does not round-trip"
    );
    parsed
}

/// The first node of a kind in the tree.
fn node(parsed: &iapyx_syntax::Parse, kind: SyntaxKind) -> SyntaxNode {
    parsed
        .syntax()
        .descendant(kind)
        .unwrap_or_else(|| panic!("no {kind:?} in the tree"))
}

fn items(parsed: &iapyx_syntax::Parse) -> Vec<Item> {
    let module = ast::ModuleDecl::cast(node(parsed, MODULE_DECL)).unwrap();
    module.items().collect()
}

/// What a statement does, as a word, for the lists the tests compare.
trait Named {
    fn name(&self) -> &'static str;
}

impl Named for StmtKind {
    fn name(&self) -> &'static str {
        match self {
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
        }
    }
}

#[test]
fn every_keyword_of_ieee_1800_is_one_only_when_the_text_is_read_as_ieee_1800() {
    // Annex B of IEEE 1800. The first block is what IEEE 1364-2005
    // reserves too; the second is what IEEE 1800 adds.
    let shared = [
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
    ];
    let added = [
        "accept_on",
        "alias",
        "always_comb",
        "always_ff",
        "always_latch",
        "assert",
        "assume",
        "before",
        "bind",
        "bin",
        "bins",
        "binsof",
        "bit",
        "break",
        "byte",
        "chandle",
        "checker",
        "class",
        "clocking",
        "const",
        "constraint",
        "context",
        "continue",
        "cover",
        "covergroup",
        "coverpoint",
        "cross",
        "dist",
        "do",
        "endchecker",
        "endclass",
        "endclocking",
        "endgroup",
        "endinterface",
        "endpackage",
        "endprogram",
        "endproperty",
        "endsequence",
        "enum",
        "eventually",
        "expect",
        "export",
        "extends",
        "extern",
        "final",
        "first_match",
        "foreach",
        "forkjoin",
        "global",
        "iff",
        "ignore_bins",
        "illegal_bins",
        "implements",
        "implies",
        "import",
        "inside",
        "int",
        "interconnect",
        "interface",
        "intersect",
        "join_any",
        "join_none",
        "let",
        "local",
        "logic",
        "longint",
        "matches",
        "modport",
        "nettype",
        "new",
        "nexttime",
        "null",
        "package",
        "packed",
        "priority",
        "program",
        "property",
        "protected",
        "pure",
        "rand",
        "randc",
        "randcase",
        "randsequence",
        "ref",
        "reject_on",
        "restrict",
        "return",
        "s_always",
        "s_eventually",
        "s_nexttime",
        "s_until",
        "s_until_with",
        "sequence",
        "shortint",
        "shortreal",
        "soft",
        "solve",
        "static",
        "string",
        "strong",
        "struct",
        "super",
        "sync_accept_on",
        "sync_reject_on",
        "tagged",
        "this",
        "throughout",
        "timeprecision",
        "timeunit",
        "type",
        "typedef",
        "union",
        "unique",
        "unique0",
        "until",
        "until_with",
        "untyped",
        "var",
        "virtual",
        "void",
        "wait_order",
        "weak",
        "wildcard",
        "with",
        "within",
    ];
    for keyword in shared {
        let kind = SyntaxKind::from_keyword(keyword).expect(keyword);
        assert!(!kind.is_systemverilog_keyword(), "{keyword}");
        // A diagnostic names both spellings of a module declaration `module`.
        let name = match keyword {
            "module" | "macromodule" => "`module`",
            _ => keyword,
        };
        assert_eq!(kind.name(), name);
        assert_eq!(
            kinds(keyword, Language::SystemVerilog),
            vec![kind],
            "{keyword}"
        );
        assert_eq!(
            kinds(keyword, Language::Verilog2005),
            vec![kind],
            "{keyword}"
        );
    }
    for keyword in added {
        assert_eq!(SyntaxKind::from_keyword(keyword), None, "{keyword}");
        let kind = SyntaxKind::systemverilog_keyword(keyword).expect(keyword);
        assert!(
            kind.is_keyword() && kind.is_systemverilog_keyword(),
            "{keyword}"
        );
        assert_eq!(kind.name(), keyword);
        assert_eq!(
            SyntaxKind::from_keyword_in(keyword, Language::Verilog2005),
            None
        );
        assert_eq!(
            SyntaxKind::from_keyword_in(keyword, Language::SystemVerilog),
            Some(kind)
        );
        assert_eq!(sv_kinds(keyword), vec![kind], "{keyword}");
        assert_eq!(
            kinds(keyword, Language::Verilog2005),
            vec![IDENT],
            "{keyword}"
        );
    }
    assert_eq!(
        sv_kinds("logic_ always_combx inside1"),
        vec![IDENT, IDENT, IDENT]
    );
    assert!(Language::SystemVerilog.is_systemverilog());
    assert!(!Language::Verilog2005.is_systemverilog());
}

#[test]
fn the_tokens_ieee_1800_adds() {
    assert_eq!(
        sv_kinds("a::b a++ a-- '{ int'(x) 16'(y)"),
        vec![
            IDENT, COLON2, IDENT, IDENT, PLUS2, IDENT, DASH2, APOSTROPHE, LBRACE, KW_int,
            APOSTROPHE, LPAREN, IDENT, RPAREN, INT_NUMBER, APOSTROPHE, LPAREN, IDENT, RPAREN
        ]
    );
    // Verilog-2005 has none of them: the words are identifiers, the
    // apostrophe opens no token, and `a++b` is three tokens.
    assert_eq!(
        kinds("a::b a++b '{ int'(x)", Language::Verilog2005),
        vec![
            IDENT, COLON, COLON, IDENT, IDENT, PLUS, PLUS, IDENT, UNKNOWN, LBRACE, IDENT, UNKNOWN,
            LPAREN, IDENT, RPAREN
        ]
    );
    assert_eq!(lex("'{").errors.len(), 1);
    assert_eq!(lex_in("'{", Language::SystemVerilog).errors.len(), 0);
    // A time literal is a number and its unit, standing directly after it
    // (§5.8); an identifier that starts like a unit is not one.
    assert_eq!(
        sv_kinds("1ns 2.1ms 100ps 1s 1fs 1us 1step 1sx ns 8'hFF '0"),
        vec![
            INT_NUMBER,
            TIME_UNIT,
            REAL_NUMBER,
            TIME_UNIT,
            INT_NUMBER,
            TIME_UNIT,
            INT_NUMBER,
            TIME_UNIT,
            INT_NUMBER,
            TIME_UNIT,
            INT_NUMBER,
            TIME_UNIT,
            INT_NUMBER,
            IDENT,
            INT_NUMBER,
            IDENT,
            IDENT,
            INT_NUMBER,
            BASE,
            BASED_DIGITS,
            UNBASED
        ]
    );
    assert_eq!(kinds("1ns", Language::Verilog2005), vec![INT_NUMBER, IDENT]);
    // The number of a time literal is an integer or a fixed-point number
    // (§5.8, A.8.4). One with an exponent takes no unit: the letters after
    // it are a name.
    for source in ["1e3ns", "1.5e3ns", "1e-3us", "1E2ps", "1e+3fs", "1e999s"] {
        assert_eq!(sv_kinds(source), vec![REAL_NUMBER, IDENT], "{source}");
    }
    assert_eq!(sv_kinds("1_000ns"), vec![INT_NUMBER, TIME_UNIT]);
    assert_eq!(sv_kinds("1_0.2_5ns"), vec![REAL_NUMBER, TIME_UNIT]);
    // The maximal munch of `++` and `--` is the language's (§A.8.3).
    assert_eq!(
        sv_kinds("a+++b a---b"),
        vec![IDENT, PLUS2, PLUS, IDENT, IDENT, DASH2, DASH, IDENT]
    );
    assert_eq!(sv_kinds(":: : ::"), vec![COLON2, COLON, COLON2]);
    // `&&&` is one token in both languages, as both references read it:
    // the condition of a timing check event in IEEE 1364 (§A.7.5.2) and
    // the guard of a pattern in IEEE 1800 (§12.6.1).
    assert_eq!(
        sv_kinds("a &&& b a && &b"),
        vec![IDENT, AND3, IDENT, IDENT, AND2, AMP, IDENT]
    );
    assert_eq!(
        kinds("a &&& b a && &b", Language::Verilog2005),
        vec![IDENT, AND3, IDENT, IDENT, AND2, AMP, IDENT]
    );
}

/// `time_literal` admits an `unsigned_number` or a `fixed_point_number`
/// before its unit (IEEE 1800-2017 §5.8, A.8.4), so `1e3ns` is the number
/// `1e3` and the name `ns`: a syntax error where one number is read, and a
/// delay before an assignment to `ns` where a statement follows.
#[test]
fn a_number_with_an_exponent_takes_no_time_unit() {
    // Each with the token its first diagnostic stands at: the unit, or the
    // token after it where a name may follow the number.
    for (item, at) in [
        ("initial x = 1e3ns;", "ns"),
        ("initial x = 1e999s;", "s"),
        ("initial x = 1.5e3ns;", "ns"),
        ("initial x = 1e-3us;", "us"),
        ("localparam real P = 1E2ps;", "ps"),
        ("initial #1e3ns x = 1.0;", "x"),
        ("assign #1e3ns a = b;", "a"),
        // The other way round: a unit after an integer is its unit, so no
        // name is left to assign to.
        ("initial #1ns = 1;", "="),
    ] {
        let source = format!("module top; real x; wire a, b; logic ns; {item} endmodule");
        let parsed = parse_systemverilog(&source);
        assert_eq!(parsed.syntax().text(), source);
        let Some(first) = parsed.diagnostics().first() else {
            panic!("`{item}` is read without a diagnostic");
        };
        let literal = source.find(item).unwrap() + item.find('1').unwrap();
        let expected = literal + source[literal..].find(at).unwrap();
        assert_eq!(
            first.range.as_usize(),
            (expected, expected + at.len()),
            "`{item}`\n{}",
            parsed.render("top.sv")
        );
    }

    let parsed = ok("module top; logic ns; initial #1e3ns = 1; endmodule");
    let delay = node(&parsed, DELAY_CONTROL);
    assert_eq!(delay.text(), "#1e3");
    assert!(!ast::Number::cast(node(&parsed, NUMBER))
        .unwrap()
        .is_time_literal());
    assert_eq!(node(&parsed, BLOCKING_ASSIGN).text(), "ns = 1;");
}

#[test]
fn compound_assignment_tokens_name_their_binary_operators() {
    // IEEE 1800-2017 §11.4.1: each compound assignment `op=` assigns the
    // result of the binary operator `op`, the four shift assignments
    // included.
    for (text, operator) in [
        ("+=", PLUS),
        ("-=", DASH),
        ("*=", STAR),
        ("/=", SLASH),
        ("%=", PERCENT),
        ("&=", AMP),
        ("|=", PIPE),
        ("^=", CARET),
        ("<<=", SHL),
        (">>=", SHR),
        ("<<<=", ASHL),
        (">>>=", ASHR),
    ] {
        let [kind] = sv_kinds(text)[..] else {
            panic!("`{text}` is not one token");
        };
        assert_eq!(
            kind.compound_assignment_operator(),
            Some(operator),
            "{text}"
        );
    }
    // A plain assignment, an increment and a decrement name no binary
    // operator.
    for kind in [EQ, PLUS2, DASH2] {
        assert_eq!(kind.compound_assignment_operator(), None, "{kind:?}");
    }
}

#[test]
fn begin_keywords_switches_the_keyword_set() {
    // `begin_keywords "1364-2001"` (§22.14): inside, the words IEEE 1800
    // reserves are identifiers again; `end_keywords` restores the set.
    let source = "`begin_keywords \"1364-2001\"\nmodule b_kw();\n  reg logic;\nendmodule\n`end_keywords\nmodule m(); logic a; endmodule\n`begin_keywords \"1800-2017\"\n`begin_keywords \"1364-2005\"\nint x;\n`end_keywords\nlogic y;\n`end_keywords\nbit z;\n";
    let parsed = ok(source);
    let modules: Vec<_> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .descriptions()
        .map(|description| description.name().unwrap().to_string())
        .collect();
    assert_eq!(modules, ["b_kw", "m"]);
    let parsed = ok(concat!(
        "`begin_keywords \"1364-2005\" module top; reg logic; endmodule\n",
        "`end_keywords module next; logic a; endmodule\n",
    ));
    let logic: Vec<_> = parsed
        .syntax()
        .descendant_tokens()
        .filter(|token| token.text() == "logic")
        .map(|token| token.kind())
        .collect();
    assert_eq!(logic, [IDENT, KW_logic]);
    assert_eq!(
        sv_kinds("`begin_keywords /* \"1800-2012\" */ \"1364-2005\" logic `end_keywords logic"),
        [IDENT, KW_logic]
    );
    // A directive is trivia, which `kinds` leaves out.
    assert_eq!(
        sv_kinds("`begin_keywords \"1364-2001\"\nlogic `end_keywords\nlogic"),
        vec![IDENT, KW_logic]
    );
    assert_eq!(
        sv_kinds("`begin_keywords \"1800-2005\"\nlogic"),
        vec![KW_logic]
    );
    // Verilog-2005 does not read the directive's effect: its words stay
    // identifiers throughout.
    assert_eq!(
        kinds(
            "`begin_keywords \"1800-2012\"\nlogic",
            Language::Verilog2005
        ),
        vec![IDENT]
    );
}

#[test]
fn the_same_text_is_read_as_two_languages() {
    // Read as Verilog-2005, `always_comb` is an identifier that names the
    // type of a variable `a`, which the block that follows contradicts.
    let source = "module m; always_comb begin a = ~b; end endmodule";
    assert!(!parse(source).is_ok());
    assert!(parse(source).render("test.sv").contains("error:"));
    assert!(parse_systemverilog(source).is_ok());
    assert!(Language::SystemVerilog.parse(source).is_ok());
    assert!(!Language::Verilog2005.parse(source).is_ok());
    // A type named by an identifier is read as Verilog-2005 reads it, a
    // declaration whose type is a name, and as the keyword it is in IEEE
    // 1800.
    let typed = "module m; logic [7:0] a; endmodule";
    let verilog = parse(typed);
    let systemverilog = parse_systemverilog(typed);
    assert!(verilog.is_ok() && systemverilog.is_ok());
    let declaration =
        |parsed: &iapyx_syntax::Parse| ast::VarDecl::cast(node(parsed, VAR_DECL)).unwrap();
    assert_eq!(declaration(&verilog).type_keyword(), Some("logic"));
    assert_eq!(
        declaration(&verilog).syntax().first_token().unwrap().kind(),
        IDENT
    );
    assert_eq!(declaration(&systemverilog).type_keyword(), Some("logic"));
    assert_eq!(
        declaration(&systemverilog)
            .syntax()
            .first_token()
            .unwrap()
            .kind(),
        KW_logic
    );
}

#[test]
fn a_module_header_in_systemverilog() {
    let parsed = ok(concat!(
        "module automatic m import p::*, q::x;\n",
        "  #(parameter int W = 8, parameter type T = logic [7:0], localparam N = 2, parameter signed [W-1:0] S = 8'sd1)\n",
        "  (input wire logic [W-1:0] a [2], output var logic q, inout z, bus.slave p2, interface p4, bus p3,\n",
        "   input .name(x), input .pair({c, d}), e, my_t [3:0] t = '0);\n",
        "  timeunit 1ns;\n",
        "  timeprecision 1ps;\n",
        "endmodule : m\n",
    ));
    let module = ast::ModuleDecl::cast(node(&parsed, MODULE_DECL)).unwrap();
    assert_eq!(module.end_label(), Some("m"));
    let header = module.header().unwrap();
    assert_eq!(header.name(), Some("m"));
    assert_eq!(header.lifetime(), Some("automatic"));
    let imports: Vec<_> = header
        .imports()
        .flat_map(|import| {
            import.items().map(|item| {
                (
                    item.package().unwrap().to_string(),
                    item.is_wildcard(),
                    item.item().map(str::to_string),
                )
            })
        })
        .collect();
    assert_eq!(
        imports,
        [
            ("p".to_string(), true, None),
            ("q".to_string(), false, Some("x".to_string()))
        ]
    );
    let params = header.params().unwrap();
    let assignments: Vec<_> = params.assignments().collect();
    assert_eq!(
        assignments
            .iter()
            .filter_map(|a| a.name())
            .collect::<Vec<_>>(),
        ["W", "T", "N", "S"]
    );
    let elements: Vec<ast::ParamDecl> = params
        .syntax()
        .child_nodes(PARAM_DECL)
        .filter_map(ast::ParamDecl::cast)
        .collect();
    assert_eq!(elements.len(), 4);
    assert!(!elements[0].is_type());
    assert!(elements[1].is_type());
    assert_eq!(elements[1].param_type(), None);
    assert_eq!(elements[3].range().unwrap().text(), "[W-1:0]");
    assert!(elements[3].is_signed());
    let ports: Vec<_> = header.ports().unwrap().ports().collect();
    assert_eq!(ports.len(), 10);
    let a = ast::PortDecl::cast(ports[0].clone()).unwrap();
    assert_eq!(a.direction(), Some("input"));
    assert_eq!(a.net_type(), Some("wire"));
    assert_eq!(a.range().unwrap().text(), "[W-1:0]");
    let dims: Vec<_> = a.names()[0]
        .dimensions()
        .map(|dimension| dimension.text().to_string())
        .collect();
    assert_eq!(dims, ["[2]"]);
    let q = ast::PortDecl::cast(ports[1].clone()).unwrap();
    assert!(q.is_var());
    assert!(!a.is_var());
    let p2 = ast::PortDecl::cast(ports[3].clone()).unwrap();
    assert_eq!(p2.text(), "bus.slave p2");
    assert_eq!(p2.names()[0].name(), Some("p2"));
    let p4 = ast::PortDecl::cast(ports[4].clone()).unwrap();
    assert_eq!(p4.text(), "interface p4");
    let p3 = ast::PortDecl::cast(ports[5].clone()).unwrap();
    assert_eq!(p3.names()[0].name(), Some("p3"));
    assert_eq!(p3.data_type().unwrap().text(), "bus");
    assert_eq!(ports[6].text(), "input .name(x)");
    assert_eq!(ports[7].text(), "input .pair({c, d})");
    let t = ast::PortDecl::cast(ports[9].clone()).unwrap();
    assert_eq!(
        t.data_type().unwrap().type_name().unwrap().name(),
        Some("my_t")
    );
    assert_eq!(t.names()[0].text(), "t = '0");
    let timeunits: Vec<_> = module.timeunits().collect();
    assert_eq!(timeunits.len(), 2);
    assert!(items(&parsed).is_empty());
    assert_eq!(timeunits[0].keyword(), Some("timeunit"));
    assert_eq!(timeunits[0].unit(), Some("1ns"));
    assert_eq!(timeunits[0].precision(), None);
    assert_eq!(timeunits[1].keyword(), Some("timeprecision"));
    assert_eq!(timeunits[0].syntax().text(), "timeunit 1ns;");
    assert_eq!(node(&parsed, IMPORT_DECL).text(), "import p::*, q::x;");
    assert!(dump(&parsed.syntax()).contains("PORT_DECL@"));
}

#[test]
fn declarations_and_their_types() {
    let parsed = ok(concat!(
        "module m;\n",
        "  int i = 0;\n",
        "  const logic [7:0] [3:0] c = '0;\n",
        "  var automatic byte b;\n",
        "  static integer k;\n",
        "  string s, names [4];\n",
        "  chandle h;\n",
        "  my_t [1:0] x, y [0:3];\n",
        "  pkg::t [7:0] z;\n",
        "  int arr[];\n",
        "  int q[$];\n",
        "  int bounded[$:7];\n",
        "  int any[*];\n",
        "  int by_string[string];\n",
        "  int by_type[integer];\n",
        "  bit [3:0] [7:0] grid [1:10];\n",
        "  wire logic [7:0] w;\n",
        "  interconnect bus;\n",
        "  wire my_net_t n;\n",
        "endmodule\n",
    ));
    let declarations: Vec<ast::VarDecl> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == VAR_DECL)
        .filter_map(ast::VarDecl::cast)
        .collect();
    assert_eq!(declarations.len(), 15);
    let by_name = |name: &str| -> ast::VarDecl {
        declarations
            .iter()
            .find(|decl| decl.names().iter().any(|item| item.name() == Some(name)))
            .unwrap()
            .clone()
    };
    let declared = |name: &str| -> ast::DeclItem {
        by_name(name)
            .names()
            .into_iter()
            .find(|item| item.name() == Some(name))
            .unwrap()
    };
    assert_eq!(by_name("i").type_keyword(), Some("int"));
    let c = by_name("c");
    assert!(c.is_const());
    assert_eq!(c.ranges().count(), 2);
    assert_eq!(c.range().unwrap().text(), "[7:0]");
    let b = by_name("b");
    assert!(b.is_var());
    assert_eq!(b.lifetime(), Some("automatic"));
    assert_eq!(by_name("k").lifetime(), Some("static"));
    assert_eq!(by_name("s").type_keyword(), Some("string"));
    let x = by_name("x");
    let data_type = x.data_type().unwrap();
    assert_eq!(data_type.type_name().unwrap().name(), Some("my_t"));
    assert_eq!(data_type.packed_dimensions().count(), 1);
    assert_eq!(
        by_name("z")
            .data_type()
            .unwrap()
            .type_name()
            .unwrap()
            .text(),
        "pkg::t"
    );
    let dimension =
        |name: &str| -> ast::UnpackedDimension { declared(name).dimensions().next().unwrap() };
    let arr = dimension("arr");
    assert!(arr.is_unbounded() && !arr.is_queue() && !arr.is_associative());
    assert!(arr.size().is_none());
    assert!(dimension("q").is_queue());
    let bounded = dimension("bounded");
    assert!(bounded.is_queue() && !bounded.is_unbounded());
    assert!(bounded.size().is_none());
    assert_eq!(bounded.queue_bound().unwrap().text(), "7");
    assert!(dimension("any").is_associative() && dimension("any").is_wildcard());
    assert!(dimension("by_string").is_associative());
    assert!(dimension("by_type").is_associative());
    assert!(!dimension("names").is_associative());
    assert_eq!(dimension("names").size().unwrap().text(), "4");
    assert_eq!(declared("y").name(), Some("y"));
    let y = declared("y").dimensions().next().unwrap();
    assert_eq!(y.range().count(), 2);
    assert!(y.size().is_none());
    assert_eq!(declared("x").dimensions().count(), 0);
    let grid = by_name("grid");
    assert_eq!(grid.ranges().count(), 2);
    assert_eq!(
        declared("grid").dimensions().next().unwrap().text(),
        "[1:10]"
    );
    let nets: Vec<ast::NetDecl> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == NET_DECL)
        .filter_map(ast::NetDecl::cast)
        .collect();
    assert_eq!(nets.len(), 3);
    assert_eq!(nets[0].net_type(), Some("wire"));
    assert_eq!(nets[0].text(), "wire logic [7:0] w;");
    assert_eq!(nets[1].net_type(), Some("interconnect"));
    assert_eq!(nets[2].names()[0].name(), Some("n"));
}

#[test]
fn var_may_stand_without_a_data_type() {
    // IEEE 1800-2017 §A.2.1.1: the data type after `var` may be left out,
    // and is then implicit; a type named after `var` stays the type.
    let parsed = ok(concat!(
        "module m;\n",
        "  var v;\n",
        "  var u = 1, w;\n",
        "  typedef logic T;\n",
        "  var T t;\n",
        "  initial begin\n",
        "    var inner;\n",
        "    inner = 1;\n",
        "  end\n",
        "endmodule\n",
    ));
    let declarations: Vec<ast::VarDecl> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == VAR_DECL)
        .filter_map(ast::VarDecl::cast)
        .collect();
    assert_eq!(declarations.len(), 4);
    let by_name = |name: &str| -> ast::VarDecl {
        declarations
            .iter()
            .find(|decl| decl.names().iter().any(|item| item.name() == Some(name)))
            .unwrap()
            .clone()
    };
    for implicit in ["v", "u", "inner"] {
        let declaration = by_name(implicit);
        assert!(declaration.is_var(), "{implicit}");
        assert!(declaration.data_type().is_none(), "{implicit}");
        assert!(declaration.range().is_none(), "{implicit}");
    }
    let u = by_name("u");
    assert_eq!(u.text(), "var u = 1, w;");
    assert_eq!(u.names().len(), 2);
    let t = by_name("t");
    assert_eq!(
        t.data_type().unwrap().type_name().unwrap().name(),
        Some("T")
    );

    // Without `var` a declaration still names its type, and the header of
    // a `for` names one after `var` (§12.7.1).
    for source in [
        "module m; const c = 1; endmodule",
        "module m; initial for (var i = 0; i < 2; i++) ; endmodule",
    ] {
        let reported = parse_systemverilog(source);
        assert!(!reported.is_ok(), "{source}");
    }
}

#[test]
fn structs_unions_enums_and_typedefs() {
    let parsed = ok(concat!(
        "module m;\n",
        "  typedef struct packed signed { bit [3:0] lo; bit [3:0] hi; } p_t;\n",
        "  typedef struct mystruct_fwd;\n",
        "  typedef enum uvec8_t;\n",
        "  typedef union tagged packed { void invalid; bit [6:0] valid; } u_t;\n",
        "  typedef enum logic [2:0] { A = 3'd0, B, C[2], D = 3'd6 } e_t;\n",
        "  typedef int triple [1:3];\n",
        "  typedef data_t my_array_t [bit];\n",
        "  typedef real_t;\n",
        "  struct { int a; int b; } ms;\n",
        "  enum { red, green = 3, blue } color, other;\n",
        "  p_t p;\n",
        "endmodule\n",
    ));
    let typedefs: Vec<ast::TypedefDecl> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == TYPEDEF_DECL)
        .filter_map(ast::TypedefDecl::cast)
        .collect();
    assert_eq!(typedefs.len(), 8);
    assert_eq!(
        typedefs
            .iter()
            .map(|t| t.name().unwrap())
            .collect::<Vec<_>>(),
        [
            "p_t",
            "mystruct_fwd",
            "uvec8_t",
            "u_t",
            "e_t",
            "triple",
            "my_array_t",
            "real_t"
        ]
    );
    let structure = typedefs[0].data_type().unwrap().struct_decl().unwrap();
    assert!(structure.is_packed() && structure.is_signed());
    let members: Vec<_> = structure.members().collect();
    assert_eq!(members.len(), 2);
    assert_eq!(members[0].type_text(), Some("bit"));
    assert_eq!(members[0].names()[0].name(), Some("lo"));
    assert!(members[0].data_type().is_none());
    assert_eq!(members[0].range().unwrap().text(), "[3:0]");
    assert!(typedefs[1].data_type().unwrap().is_forward());
    assert!(typedefs[2].data_type().unwrap().is_forward());
    assert!(typedefs[7].is_forward() && typedefs[7].data_type().is_none());
    assert_eq!(typedefs[7].text(), "typedef real_t;");
    let union = typedefs[3].data_type().unwrap().union_decl().unwrap();
    assert!(union.is_tagged() && union.is_packed());
    assert_eq!(union.members().count(), 2);
    assert_eq!(union.members().next().unwrap().type_text(), Some("void"));
    let enumeration = typedefs[4].data_type().unwrap().enum_decl().unwrap();
    assert_eq!(
        enumeration.base_type().map(|t| t.text().to_string()),
        Some("logic [2:0]".to_string())
    );
    let names: Vec<_> = enumeration.names().collect();
    assert_eq!(
        names.iter().map(|n| n.name().unwrap()).collect::<Vec<_>>(),
        ["A", "B", "C", "D"]
    );
    assert_eq!(names[0].value().unwrap().text(), "3'd0");
    assert_eq!(names[1].value().map(|_| "value"), None);
    assert_eq!(names[2].range().unwrap().text(), "[2]");
    assert_eq!(typedefs[5].dimensions().count(), 1);
    let array = typedefs[6].dimensions().next().unwrap();
    assert!(array.is_associative());
    let items = items(&parsed);
    assert_eq!(items[0].kind(), TYPEDEF_DECL);
    let ms = match &items[8] {
        Item::Var(decl) => decl.clone(),
        _ => unreachable!(),
    };
    assert!(!ms.data_type().unwrap().struct_decl().unwrap().is_packed());
    let color = match &items[9] {
        Item::Var(decl) => decl.clone(),
        _ => unreachable!(),
    };
    let enum_type = color.data_type().unwrap().enum_decl().unwrap();
    assert_eq!(enum_type.names().count(), 3);
    assert_eq!(color.names()[1].name(), Some("other"));
    let p = match &items[10] {
        Item::Var(decl) => decl.clone(),
        _ => unreachable!(),
    };
    assert_eq!(
        p.data_type().unwrap().type_name().unwrap().name(),
        Some("p_t")
    );
}

#[test]
fn a_struct_member_reads_its_type_past_its_attributes_and_rand_qualifier() {
    // §A.2.2.1 `struct_union_member ::= { attribute_instance }
    // [ random_qualifier ] data_type_or_void
    // list_of_variable_decl_assignments ;`: the attribute instances and the
    // `rand` / `randc` qualifier (§18.4) stand in the member before its type.
    for (member, type_text, data_type) in [
        ("bit [3:0] plain;", Some("bit"), None),
        ("(* keep *) bit [3:0] attributed;", Some("bit"), None),
        ("rand bit [3:0] random;", Some("bit"), None),
        ("randc bit [3:0] cyclic;", Some("bit"), None),
        ("(* keep *) rand bit [3:0] both;", Some("bit"), None),
        (
            "(* keep, mark_debug = \"true\" *) randc bit [3:0] two;",
            Some("bit"),
            None,
        ),
        ("void none;", Some("void"), None),
        ("(* keep *) void none;", Some("void"), None),
        ("rand void none;", Some("void"), None),
        ("rand event ev;", Some("event"), None),
        ("rand logic signed [7:0] bus;", Some("logic"), None),
        ("rand int a, b;", Some("int"), None),
        ("named_t x;", Some("named_t"), Some("named_t")),
        ("rand named_t x;", Some("named_t"), Some("named_t")),
    ] {
        let parsed = ok(&format!(
            "module m; typedef struct {{ {member} }} t; endmodule"
        ));
        let structure = ast::StructDecl::cast(node(&parsed, STRUCT_DECL)).unwrap();
        let members: Vec<_> = structure.members().collect();
        assert_eq!(members.len(), 1, "{member}");
        assert_eq!(members[0].type_text(), type_text, "{member}");
        let data_type_of = members[0].data_type();
        assert_eq!(
            data_type_of.as_ref().map(|data_type| data_type.text()),
            data_type,
            "{member}"
        );
    }
}

#[test]
fn typedef_declarations_distinguish_forward_declarations_from_definitions() {
    for (declaration, is_forward) in [
        ("typedef s;", true),
        ("typedef struct s2;", true),
        ("typedef enum e3;", true),
        ("typedef union u4;", true),
        ("typedef struct { int member; } s2;", false),
        ("typedef enum { Value } e3;", false),
        ("typedef union { int member; } u4;", false),
        ("typedef existing_t alias_t;", false),
        ("typedef int x;", false),
        ("typedef logic x;", false),
        ("typedef bit x;", false),
        ("typedef byte x;", false),
        ("typedef shortint x;", false),
        ("typedef longint x;", false),
        ("typedef integer x;", false),
        ("typedef time x;", false),
        ("typedef real x;", false),
        ("typedef shortreal x;", false),
        ("typedef realtime x;", false),
        ("typedef string x;", false),
        ("typedef chandle x;", false),
        ("typedef event x;", false),
        ("typedef int unsigned x;", false),
        ("typedef logic [3:0] x;", false),
        ("typedef int x [3];", false),
    ] {
        let parsed = ok(&format!("module m; {declaration} endmodule"));
        let typedef = ast::TypedefDecl::cast(node(&parsed, TYPEDEF_DECL)).unwrap();
        assert_eq!(typedef.is_forward(), is_forward, "{declaration}");
    }
}

#[test]
fn a_typedef_declaration_names_the_basic_data_type_it_writes() {
    for (declaration, basic) in [
        ("typedef s;", None),
        ("typedef class c;", Some("class")),
        ("typedef interface class ic;", Some("interface class")),
        ("typedef struct s2;", Some("struct")),
        ("typedef enum e3;", Some("enum")),
        ("typedef union u4;", Some("union")),
        ("typedef struct { int member; } s2;", Some("struct")),
        ("typedef enum { Value } e3;", Some("enum")),
        ("typedef union { int member; } u4;", Some("union")),
        ("typedef existing_t alias_t;", None),
        ("typedef int x;", None),
        ("typedef logic [3:0] x;", None),
        ("typedef int x [3];", None),
    ] {
        let parsed = ok(&format!("module m; {declaration} endmodule"));
        let typedef = ast::TypedefDecl::cast(node(&parsed, TYPEDEF_DECL)).unwrap();
        assert_eq!(typedef.basic_data_type(), basic, "{declaration}");
    }
}

#[test]
fn event_is_a_data_type() {
    // §A.2.2.1 lists `event` among the alternatives of `data_type`, so a
    // typedef names the event type (§15.5), and a port takes it as its type
    // (§A.1.3). A declaration of an event keeps its own node.
    let parsed = ok(concat!(
        "module m;\n",
        "  typedef event ev_t;\n",
        "  ev_t done [2];\n",
        "  event plain;\n",
        "endmodule\n",
        "module top(input event ev, ev_t other, event third); endmodule\n",
    ));
    let typedef = ast::TypedefDecl::cast(node(&parsed, TYPEDEF_DECL)).unwrap();
    assert_eq!(typedef.text(), "typedef event ev_t;");
    assert_eq!(typedef.name(), Some("ev_t"));
    assert!(!typedef.is_forward());
    assert!(typedef.data_type().is_none());
    assert_eq!(typedef.dimensions().count(), 0);
    let declarations: Vec<ast::VarDecl> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == VAR_DECL)
        .filter_map(ast::VarDecl::cast)
        .collect();
    assert_eq!(declarations.len(), 1);
    let done = &declarations[0];
    assert_eq!(done.names()[0].name(), Some("done"));
    assert_eq!(
        done.data_type().unwrap().type_name().unwrap().name(),
        Some("ev_t")
    );
    assert_eq!(done.names()[0].dimensions().count(), 1);
    let module = ast::ModuleDecl::cast(node(&parsed, MODULE_DECL)).unwrap();
    assert_eq!(
        module.items().map(|item| item.kind()).collect::<Vec<_>>(),
        [TYPEDEF_DECL, VAR_DECL, EVENT_DECL]
    );
    assert_eq!(node(&parsed, EVENT_DECL).text(), "event plain;");
    let top = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == MODULE_DECL)
        .filter_map(ast::ModuleDecl::cast)
        .find(|module| module.name() == Some("top"))
        .unwrap();
    let ports: Vec<_> = top
        .header()
        .unwrap()
        .ports()
        .unwrap()
        .ports()
        .map(|port| ast::PortDecl::cast(port).unwrap())
        .collect();
    assert_eq!(
        ports.iter().map(|port| port.text()).collect::<Vec<_>>(),
        ["input event ev", "ev_t other", "event third"]
    );
    assert_eq!(
        ports
            .iter()
            .map(ast::PortDecl::direction)
            .collect::<Vec<_>>(),
        [Some("input"), None, None]
    );
    // `event` is a keyword type: it is a token of the port, not a node.
    assert!(ports[0].data_type().is_none() && ports[2].data_type().is_none());
    assert_eq!(ports[1].data_type().unwrap().text(), "ev_t");
    let names: Vec<_> = ports.iter().flat_map(ast::PortDecl::names).collect();
    assert_eq!(
        names
            .iter()
            .map(|name| name.name().unwrap())
            .collect::<Vec<_>>(),
        ["ev", "other", "third"]
    );
}

#[test]
fn a_package_export_names_a_wildcard_or_items() {
    // The three shapes of `package_export_declaration` (§26.6).
    for source in [
        "package p; typedef logic [7:0] byte_t; endpackage\npackage q; import p::*; export p::*; endpackage\n",
        "package p; typedef logic [7:0] byte_t; endpackage\npackage r; import p::byte_t; export p::byte_t; endpackage\n",
        "package p; typedef logic [7:0] byte_t; endpackage\npackage s; import p::*; export *::*; endpackage\n",
        "package p; typedef int a_t; typedef int b_t; endpackage\npackage t; import p::*; export p::a_t, p::b_t; endpackage\n",
    ] {
        let parsed = ok(source);
        assert!(parsed.syntax().descendant(EXPORT_DECL).is_some());
    }
    // The form the grammar does not have is reported.
    assert!(!parse_systemverilog("package s; export *::export; endpackage\n").is_ok());
    assert!(!parse_systemverilog("package s; export p::; endpackage\n").is_ok());
}

#[test]
fn an_open_range_may_open_a_case_inside_arm() {
    // `open_range_list ::= value_range { , value_range }`, and a
    // `value_range` may be `[ expression : expression ]` (§12.5.4, §A.6.7):
    // the range can be the first element of the arm, not only a later one.
    for source in [
        "module top;\n  int r;\n  initial begin\n    case (r) inside\n      [0:3]: r = 1;\n      default: r = 2;\n    endcase\n  end\nendmodule\n",
        "module top;\n  int r;\n  initial begin\n    case (r) inside\n      [5:6], 1: r = 1;\n    endcase\n  end\nendmodule\n",
        "module top;\n  int r;\n  initial begin\n    casez (r) inside\n      [0:1]: r = 1;\n    endcase\n  end\nendmodule\n",
        "module top;\n  int r;\n  initial begin\n    case (r) inside\n      1, [5:6]: r = 1;\n    endcase\n  end\nendmodule\n",
    ] {
        ok(source);
    }
    // A range is only an arm opener under `inside`; a plain case still
    // refuses it, and an unclosed range is still reported.
    assert!(!parse_systemverilog(
        "module top; int r; initial case (r) [0:3]: r = 1; endcase endmodule\n"
    )
    .is_ok());
    assert!(!parse_systemverilog(
        "module top; int r; initial case (r) inside [0:3: r = 1; endcase endmodule\n"
    )
    .is_ok());
}

#[test]
fn an_empty_named_argument_and_type_expr_as_an_item_type() {
    // `. identifier ( [ expression ] )`: the expression is optional (§A.8.1).
    for source in [
        "module top;\n  function int f(int a = 1, int b = 2);\n    return a + b;\n  endfunction\n  int r;\n  initial r = f(.a(3), .b());\nendmodule\n",
        "module top;\n  task t(int a = 1); endtask\n  initial t(.a());\nendmodule\n",
    ] {
        ok(source);
    }
    // An unclosed named argument is still reported.
    assert!(!parse_systemverilog("module top; initial t(.a(; endmodule\n").is_ok());
    // `type ( expression )` is a data type at item level (§A.2.2.1).
    for source in [
        "module top;\n  logic [7:0] a;\n  type(a) b;\nendmodule\n",
        "module top;\n  type(bit [7:0]) b;\nendmodule\n",
        "module top;\n  int x;\n  type(x) y;\n  assign y = 0;\nendmodule\n",
        "package p;\n  logic [7:0] a;\n  type(a) b;\nendpackage\n",
        "module top;\n  logic a;\n  initial begin type(a) b; b = 1; end\nendmodule\n",
    ] {
        ok(source);
    }
    assert!(!parse_systemverilog("module top; type(a b; endmodule\n").is_ok());
}

#[test]
fn packages_interfaces_and_modports() {
    let parsed = ok(concat!(
        "package mypkg;\n",
        "  parameter int W = 8;\n",
        "  typedef logic [W-1:0] word_t;\n",
        "  localparam type T = bit;\n",
        "  function automatic int add(int a, input int b = 1);\n",
        "    return a + b;\n",
        "  endfunction : add\n",
        "  export *::*;\n",
        "endpackage : mypkg\n",
        "import mypkg::*;\n",
        "interface bus #(parameter W = 8) (input logic clk);\n",
        "  logic [W-1:0] data;\n",
        "  modport master (input clk, output logic [W-1:0] data, output .ready(clk), import task drive, export function get_data);\n",
        "  modport slave (input data, clk);\n",
        "endinterface : bus\n",
        "module top import mypkg::word_t;\n",
        "  (bus.slave b, bus bus2, interface p, .named(x), {a, b});\n",
        "  bus #(.W(4)) inst (.clk(clk));\n",
        "  initial $display(\":assert: (%d == 4)\", mypkg::add(1, 3));\n",
        "endmodule\n",
    ));
    let descriptions: Vec<_> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .descriptions()
        .map(|description| {
            (
                description.name().unwrap().to_string(),
                description.syntax().kind(),
            )
        })
        .collect();
    assert_eq!(
        descriptions,
        [
            ("mypkg".to_string(), PACKAGE_DECL),
            ("bus".to_string(), INTERFACE_DECL),
            ("top".to_string(), MODULE_DECL)
        ]
    );
    let package = ast::PackageDecl::cast(node(&parsed, PACKAGE_DECL)).unwrap();
    let package_items: Vec<_> = package.items().collect();
    assert_eq!(
        package_items.iter().map(Item::kind).collect::<Vec<_>>(),
        [
            PARAM_DECL,
            TYPEDEF_DECL,
            PARAM_DECL,
            FUNCTION_DECL,
            EXPORT_DECL
        ]
    );
    assert_eq!(package.text(), package.syntax().text());
    let interface = ast::InterfaceDecl::cast(node(&parsed, INTERFACE_DECL)).unwrap();
    assert_eq!(interface.header().unwrap().name(), Some("bus"));
    assert_eq!(interface.items().count(), 3);
    let modports: Vec<_> = interface.modports().collect();
    assert_eq!(modports.len(), 2);
    let modport_items: Vec<_> = modports
        .iter()
        .flat_map(|modport| modport.items())
        .collect();
    assert_eq!(
        modport_items
            .iter()
            .map(|item| item.name().unwrap())
            .collect::<Vec<_>>(),
        ["master", "slave"]
    );
    let master: Vec<_> = modport_items[0].ports().collect();
    assert_eq!(master.len(), 5);
    assert_eq!(master[0].direction(), Some("input"));
    assert_eq!(master[0].names().len(), 1);
    assert_eq!(master[1].direction(), Some("output"));
    assert_eq!(master[1].text(), "output logic [W-1:0] data");
    assert_eq!(master[2].direction(), Some("output"));
    assert_eq!(master[2].names()[0].text(), ".ready(clk)");
    assert!(master[3].is_import() && !master[3].is_export());
    assert_eq!(master[3].name(), Some("drive"));
    assert!(master[4].is_export() && !master[4].is_import());
    assert_eq!(master[4].name(), Some("get_data"));
    let slave: Vec<_> = modport_items[1].ports().collect();
    assert_eq!(slave[0].names().len(), 2);
    let module = ast::ModuleDecl::cast(node(&parsed, MODULE_DECL)).unwrap();
    let header = module.header().unwrap();
    assert_eq!(header.imports().count(), 1);
    let ports: Vec<_> = header.ports().unwrap().ports().collect();
    assert_eq!(ports.len(), 5);
    assert_eq!(ports[0].text(), "bus.slave b");
    assert_eq!(ports[1].text(), "bus bus2");
    assert_eq!(ports[2].text(), "interface p");
    assert_eq!(ports[3].text(), ".named(x)");
    assert_eq!(ports[4].text(), "{a, b}");
    let top_items: Vec<_> = module.items().collect();
    assert_eq!(top_items.len(), 2);
    match &top_items[0] {
        Item::Instantiation(instantiation) => {
            assert_eq!(instantiation.target(), Some("bus"));
            assert_eq!(instantiation.instances().count(), 1);
        }
        _ => unreachable!(),
    }
}

#[test]
fn ansi_port_types_do_not_require_a_direction() {
    let parsed = ok(concat!(
        "package p; typedef logic signal_t; endpackage\n",
        "interface bus(input logic clk); modport slave(input clk); endinterface\n",
        "module dut(logic clk, input logic enable, logic reset, p::signal_t signal, bus.slave b); endmodule\n",
    ));
    let module = ast::ModuleDecl::cast(node(&parsed, MODULE_DECL)).unwrap();
    let ports: Vec<_> = module
        .header()
        .unwrap()
        .ports()
        .unwrap()
        .ports()
        .map(|port| ast::PortDecl::cast(port).unwrap())
        .collect();
    assert_eq!(
        ports
            .iter()
            .map(ast::PortDecl::direction)
            .collect::<Vec<_>>(),
        [None, Some("input"), None, None, None]
    );
    let names: Vec<_> = ports.iter().flat_map(ast::PortDecl::names).collect();
    assert_eq!(
        names
            .iter()
            .map(|name| name.name().unwrap())
            .collect::<Vec<_>>(),
        ["clk", "enable", "reset", "signal", "b"]
    );
    assert_eq!(ports[3].data_type().unwrap().text(), "p::signal_t");
    assert_eq!(ports[4].text(), "bus.slave b");
}

#[test]
fn inherited_ansi_ports_keep_their_declarators() {
    let parsed = ok("module dut(input logic a, b [2], c = 1, d); endmodule");
    let list = ast::PortList::cast(node(&parsed, PORT_LIST)).unwrap();
    let ports: Vec<_> = list
        .ports()
        .map(|p| ast::PortDecl::cast(p).unwrap())
        .collect();
    assert_eq!(ports.len(), 4);
    let names: Vec<_> = ports.iter().flat_map(ast::PortDecl::names).collect();
    assert_eq!(
        names
            .iter()
            .map(|item| item.name().unwrap())
            .collect::<Vec<_>>(),
        ["a", "b", "c", "d"]
    );
    assert_eq!(ports[0].direction(), Some("input"));
    assert!(ports[1..].iter().all(|port| port.direction().is_none()));
    assert_eq!(names[1].dimensions().next().unwrap().text(), "[2]");
    assert!(names[1].value().is_none());
    assert_eq!(names[2].value().unwrap().text(), "1");

    let non_ansi = ok("module dut(a, b, {c, d}); input a, b, c, d; endmodule");
    let list = ast::PortList::cast(node(&non_ansi, PORT_LIST)).unwrap();
    assert_eq!(
        list.ports().map(|p| p.kind()).collect::<Vec<_>>(),
        [PORT, PORT, PORT]
    );
    assert_eq!(list.ports().last().unwrap().text(), "{c, d}");
}

#[test]
fn ref_port_direction_in_module_headers_bodies_and_modports() {
    for source in [
        "module child(ref logic p); endmodule",
        "module child(p); ref logic p; endmodule",
    ] {
        let parsed = ok(source);
        let port = ast::PortDecl::cast(node(&parsed, PORT_DECL)).unwrap();
        assert_eq!(port.direction(), Some("ref"));
        assert_eq!(port.names()[0].name(), Some("p"));
    }
    let parsed = ok("module m(a, b); input wire a; ref logic b; endmodule");
    let body = items(&parsed);
    let [Item::Port(input), Item::Port(reference)] = body.as_slice() else {
        panic!("expected two body port declarations");
    };
    assert_eq!(input.direction(), Some("input"));
    assert_eq!(reference.direction(), Some("ref"));
    assert_eq!(reference.names()[0].name(), Some("b"));

    let parsed = ok("interface bus; logic p; modport sink(ref p); endinterface");
    let port = ast::ModportPort::cast(node(&parsed, MODPORT_PORT)).unwrap();
    assert_eq!(port.direction(), Some("ref"));
    assert_eq!(port.name(), Some("p"));
}

#[test]
fn if_is_invalid_in_an_interface_port_header() {
    let parsed =
        parse_systemverilog("interface bus; endinterface module child(if (bus) b); endmodule");
    assert!(parsed
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("expected a port, found `if`")));
}

#[test]
fn processes_and_statements_of_ieee_1800() {
    let parsed = ok(concat!(
        "module m;\n",
        "  logic a, b;\n",
        "  int arr[4];\n",
        "  always_comb a = ~b;\n",
        "  always_ff @(posedge clk iff en) q <= d;\n",
        "  always_latch if (a) q <= b;\n",
        "  final $display(\"done\");\n",
        "  initial begin : main\n",
        "    int i = 0;\n",
        "    do begin\n",
        "      i++;\n",
        "      --i;\n",
        "      arr[i] = i;\n",
        "      void'(check(i));\n",
        "      if (i == 2) break;\n",
        "      else continue;\n",
        "    end while (i < 4);\n",
        "    foreach (arr[j, k]) arr[j] = k;\n",
        "    fork : threads\n",
        "      a <= #1 b;\n",
        "    join_any : threads\n",
        "    fork a = 1; join_none\n",
        "    label: a = 2;\n",
        "    unique if (a) b = 1;\n",
        "    priority casez (a) inside 1, [2:4]: b = 1; default b = 0; endcase\n",
        "    return_val = f();\n",
        "  end : main\n",
        "endmodule\n",
    ));
    let always: Vec<_> = items(&parsed)
        .iter()
        .filter(|item| matches!(item, Item::Process(node) if node.kind() == ALWAYS))
        .map(|item| match item {
            Item::Process(node) => ast::Always::cast(node.clone()).unwrap(),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(
        always
            .iter()
            .map(|a| a.keyword().unwrap())
            .collect::<Vec<_>>(),
        ["always_comb", "always_ff", "always_latch"]
    );
    assert!(always[1].sensitivity().is_some());
    assert!(node(&parsed, EVENT_EXPR)
        .text()
        .starts_with("posedge clk iff en"));
    let final_block = ast::Final::cast(node(&parsed, FINAL)).unwrap();
    assert!(final_block.statement().is_some());
    let block = ast::SeqBlock::cast(
        ast::SourceFile::cast(parsed.syntax())
            .unwrap()
            .syntax()
            .descendants()
            .find(|node| node.kind() == SEQ_BLOCK && node.child_text(NAME) == Some("main"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(block.name(), Some("main"));
    assert_eq!(block.items().count(), 1);
    let statements: Vec<Stmt> = block.statements().collect();
    let shapes: Vec<&str> = statements.iter().map(|stmt| stmt.kind().name()).collect();
    assert_eq!(
        shapes,
        ["do-while", "foreach", "par", "par", "blocking", "if", "case", "blocking"]
    );
    // The statements inside the `do` body, read through the view.
    match statements[0].kind() {
        StmtKind::DoWhile(do_while) => {
            assert_eq!(do_while.condition().unwrap().text(), "i < 4");
            let body = match do_while.body().unwrap().kind() {
                StmtKind::Seq(block) => block.clone(),
                kind => panic!("{kind:?}"),
            };
            let inner: Vec<&str> = body.statements().map(|stmt| stmt.kind().name()).collect();
            assert_eq!(
                inner,
                ["increment", "increment", "blocking", "expression", "if"]
            );
        }
        kind => panic!("{kind:?}"),
    }
    let inc = ast::IncDecStmt::cast(node(&parsed, INC_DEC_STMT)).unwrap();
    assert_eq!(inc.operator(), Some("++"));
    assert!(!inc.is_prefix());
    let void = ast::ExprStmt::cast(node(&parsed, EXPR_STMT)).unwrap();
    match void.expr().unwrap() {
        Expr::Node(ExprKind::Cast(cast)) => assert_eq!(cast.type_text(), Some("void")),
        expression => panic!("{expression:?}"),
    }
    match statements[1].kind() {
        StmtKind::Foreach(foreach) => {
            assert_eq!(foreach.array().unwrap().name(), Some("arr"));
            assert_eq!(foreach.loop_variables(), ["j", "k"]);
        }
        kind => panic!("{kind:?}"),
    }
    let par = ast::ParBlock::cast(node(&parsed, PAR_BLOCK)).unwrap();
    assert_eq!(par.name(), Some("threads"));
    assert_eq!(par.join_kind(), Some("join_any"));
    let qualified = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == IF_STMT)
        .filter_map(ast::IfStmt::cast)
        .find(|statement| statement.qualifier().is_some())
        .expect("a qualified if");
    assert_eq!(qualified.qualifier(), Some("unique"));
    let plain = ast::IfStmt::cast(node(&parsed, IF_STMT)).unwrap();
    assert_eq!(plain.qualifier(), None);
    let case = ast::CaseStmt::cast(node(&parsed, CASE_STMT)).unwrap();
    assert_eq!(case.keyword(), Some("casez"));
    assert_eq!(case.qualifier(), Some("priority"));
    assert!(case.is_inside() && !case.is_matches());
    let ranges: Vec<_> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == VALUE_RANGE)
        .collect();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].text(), "[2:4]");
    let increments: Vec<_> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == INC_DEC_STMT)
        .filter_map(ast::IncDecStmt::cast)
        .collect();
    assert_eq!(increments.len(), 2);
    assert_eq!(
        increments
            .iter()
            .map(|statement| (statement.operator(), statement.is_prefix()))
            .collect::<Vec<_>>(),
        [(Some("++"), false), (Some("--"), true)]
    );
}

/// The `edge` keyword and the `iff` qualifier of an event control (IEEE
/// 1800 §9.4.2, §9.4.2.3): each item carries the edge written before it
/// and the condition written after it, which qualifies that item alone,
/// as `iff` has precedence over `or`. An `iff` belongs to the form in
/// parentheses and an unparenthesized `@` names one event, and the
/// `edge [01]` of a timing check is no form of an event control. Read as
/// Verilog-2005, `edge` is a keyword that opens no event and `iff` is an
/// identifier.
#[test]
fn an_event_control_item_carries_its_edge_and_its_iff_condition() {
    let parsed = ok(concat!(
        "module m;\n",
        "  logic clk, rst, en, a, b, c, d, x, y;\n",
        "  always_ff @(posedge clk iff en) x <= y;\n",
        "  always @(a or b iff c) x = y;\n",
        "  always @(edge clk iff en == 1, negedge rst or d) x = y;\n",
        "  always @(a) x = y;\n",
        "  always @clk x = y;\n",
        "  always @(edge clk) x = y;\n",
        "endmodule\n",
    ));
    let events: Vec<String> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == EVENT_CONTROL)
        .filter_map(ast::EventControl::cast)
        .map(|control| {
            control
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
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .collect();
    assert_eq!(
        events,
        [
            "posedge clk iff en",
            "a | b iff c",
            "edge clk iff en == 1 | negedge rst | d",
            "a",
            "clk",
            "edge clk",
        ]
    );
    let refused = [
        (
            Language::SystemVerilog,
            "module m; logic clk, en, x; always @clk iff en x = 1; endmodule",
            "found `iff`",
        ),
        (
            Language::SystemVerilog,
            "module m; logic clk, x; always @(edge [01] clk) x = 1; endmodule",
            "found `[`",
        ),
        (
            Language::Verilog2005,
            "module m; reg clk, x; always @(edge clk) x = 1; endmodule",
            "found `edge`",
        ),
        (
            Language::Verilog2005,
            "module m; reg a, b, x; always @(a iff b) x = 1; endmodule",
            "found `iff`",
        ),
    ];
    for (language, source, message) in refused {
        let parsed = language.parse(source);
        assert!(
            parsed
                .diagnostics()
                .iter()
                .any(|d| d.message.contains(message)),
            "{source}: {}",
            parsed.render("test.v")
        );
    }
    let identifier = Language::Verilog2005.parse(concat!(
        "module m;\n",
        "  reg x;\n",
        "  event iff;\n",
        "  always @(iff) x = 1;\n",
        "endmodule\n",
    ));
    assert!(identifier.is_ok(), "{}", identifier.render("test.v"));
}

#[test]
fn an_edge_keyword_in_an_event_control_requires_parentheses() {
    for (statement, keyword) in [
        ("always @edge clk q = 1;", "edge"),
        ("always @posedge clk q = 1;", "posedge"),
        ("always @negedge clk q = 1;", "negedge"),
        ("initial q <= @edge clk 1;", "edge"),
        ("initial q <= repeat (2) @edge clk 1;", "edge"),
    ] {
        let source = format!("module top; logic clk, a, q; {statement} endmodule");
        let parsed = parse_systemverilog(&source);
        let [diagnostic] = parsed.diagnostics() else {
            panic!(
                "{statement}: expected one diagnostic\n{}",
                parsed.render("top.sv")
            );
        };
        assert_eq!(
            parsed.syntax().text_at(diagnostic.range),
            keyword,
            "{statement}"
        );
    }
}

/// A list of events stands in parentheses (IEEE 1800 A.6.5; IEEE 1364-2005
/// A.6.5): one written after an `@` without them is reported once, at the
/// first `or` or `,`.
#[test]
fn a_list_of_events_in_an_event_control_requires_parentheses() {
    for (item, separator) in [
        ("always @a or b q = 1;", "or"),
        ("always @a, b q = 1;", ","),
        ("always @a or b, clk q = 1;", "or"),
        ("always @a or edge clk q = 1;", "or"),
        ("initial q <= @a or b 1;", "or"),
        ("initial q = repeat (2) @a, b 1;", ","),
        ("initial begin @a or b; end", "or"),
        ("clocking cb @a or b; endclocking", "or"),
        ("covergroup cg @a or b; endgroup", "or"),
    ] {
        let source = format!("module top; logic clk, a, b, q; {item} endmodule");
        for language in [Language::SystemVerilog, Language::Verilog2005] {
            let systemverilog_alone = ["clocking", "covergroup", "edge"]
                .iter()
                .any(|word| item.contains(word));
            if language == Language::Verilog2005 && systemverilog_alone {
                continue;
            }
            let source = match language {
                Language::Verilog2005 => source.replace("logic", "reg"),
                _ => source.clone(),
            };
            let parsed = language.parse(&source);
            let [diagnostic] = parsed.diagnostics() else {
                panic!(
                    "{item}: expected one diagnostic\n{}",
                    parsed.render("top.sv")
                );
            };
            assert_eq!(
                parsed.syntax().text_at(diagnostic.range),
                separator,
                "{item}"
            );
            assert!(
                diagnostic.message.contains("requires parentheses"),
                "{item}"
            );
        }
    }
    ok(concat!(
        "module top;\n",
        "  logic clk, a, b, q;\n",
        "  event e;\n",
        "  always @(a or b, clk) q = 1;\n",
        "  initial begin @e; @clk q <= @a 1; @(a, b); end\n",
        "  property p; @clk a or b; endproperty\n",
        "endmodule\n",
    ));
}

#[test]
fn unit_scope_names_the_target_of_an_assignment_at_the_start_of_a_statement() {
    let parsed = ok(concat!(
        "int x;\n",
        "module m;\n",
        "  initial begin\n",
        "    $unit::x = 1;\n",
        "    $unit::x <= 2;\n",
        "    $unit::x[3] = 1;\n",
        "    $unit::x = $unit::x + 1;\n",
        "    $unit::t(3);\n",
        "    $display(\"x\", $unit::x);\n",
        "    $finish;\n",
        "    $stop;\n",
        "  end\n",
        "endmodule\n",
    ));
    let statements = initial_statements(&parsed);
    assert_eq!(
        statements
            .iter()
            .map(|stmt| stmt.kind().name())
            .collect::<Vec<_>>(),
        [
            "blocking",
            "nonblocking",
            "blocking",
            "blocking",
            "task",
            "task",
            "task",
            "task"
        ]
    );
    let assignments: Vec<(SyntaxKind, String, String)> = statements[..4]
        .iter()
        .map(|stmt| {
            let (kind, target, value) = match stmt.kind() {
                StmtKind::Blocking(assign) => (
                    BLOCKING_ASSIGN,
                    assign.lvalue().unwrap(),
                    assign.value().unwrap(),
                ),
                StmtKind::Nonblocking(assign) => (
                    NONBLOCKING_ASSIGN,
                    assign.lvalue().unwrap(),
                    assign.value().unwrap(),
                ),
                kind => panic!("{kind:?}"),
            };
            (
                kind,
                target.syntax().text().to_string(),
                value.text().to_string(),
            )
        })
        .collect();
    assert_eq!(
        assignments
            .iter()
            .map(|(kind, _, _)| *kind)
            .collect::<Vec<_>>(),
        [
            BLOCKING_ASSIGN,
            NONBLOCKING_ASSIGN,
            BLOCKING_ASSIGN,
            BLOCKING_ASSIGN
        ]
    );
    assert_eq!(
        assignments
            .iter()
            .map(|(_, target, _)| target.as_str())
            .collect::<Vec<_>>(),
        ["$unit::x", "$unit::x", "$unit::x[3]", "$unit::x"]
    );
    assert_eq!(
        assignments
            .iter()
            .map(|(_, _, value)| value.as_str())
            .collect::<Vec<_>>(),
        ["1", "2", "1", "$unit::x + 1"]
    );
    let StmtKind::Blocking(plain) = statements[0].kind() else {
        panic!("{:?}", statements[0].kind());
    };
    let target = ast::PathExpr::cast(plain.lvalue().unwrap().expr().unwrap()).unwrap();
    assert_eq!(target.segments().collect::<Vec<_>>(), ["$unit", "x"]);
    assert!(target.is_system());
    assert_eq!(target.selects().count(), 0);
    let StmtKind::Blocking(selected) = statements[2].kind() else {
        panic!("{:?}", statements[2].kind());
    };
    let target = ast::PathExpr::cast(selected.lvalue().unwrap().expr().unwrap()).unwrap();
    assert_eq!(
        target
            .selects()
            .map(|node| node.text().to_string())
            .collect::<Vec<_>>(),
        ["[3]"]
    );
    let StmtKind::Blocking(read) = statements[3].kind() else {
        panic!("{:?}", statements[3].kind());
    };
    let value = read.value().unwrap();
    let path = ast::PathExpr::cast(value.descendant(PATH_EXPR).unwrap()).unwrap();
    assert_eq!(path.segments().collect::<Vec<_>>(), ["$unit", "x"]);
    assert!(path.is_system());
    let calls: Vec<(String, Vec<String>)> = statements[4..]
        .iter()
        .map(|stmt| match stmt.kind() {
            StmtKind::Task(task) => {
                let call = task.call().expect("the task enable is a call");
                let callee = call.callee().unwrap();
                let args = call
                    .args()
                    .map(|args| args.exprs().map(|arg| arg.text().to_string()).collect())
                    .unwrap_or_default();
                (callee.syntax().text().to_string(), args)
            }
            kind => panic!("{kind:?}"),
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("$unit::t".to_string(), vec!["3".to_string()]),
            (
                "$display".to_string(),
                vec!["\"x\"".to_string(), "$unit::x".to_string()],
            ),
            ("$finish".to_string(), vec![]),
            ("$stop".to_string(), vec![]),
        ]
    );
    let parsed = ok(concat!(
        "int x;\n",
        "module m;\n",
        "  initial $unit::x = 1;\n",
        "  initial step: (* keep *) $unit::x += 3;\n",
        "  initial $unit::x++;\n",
        "  initial if (x) $unit::x <= #1 0;\n",
        "endmodule\n",
    ));
    let outer: Vec<Stmt> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == INITIAL)
        .filter_map(ast::Initial::cast)
        .filter_map(|initial| initial.statement())
        .collect();
    assert_eq!(
        outer
            .iter()
            .map(|stmt| stmt.kind().name())
            .collect::<Vec<_>>(),
        ["blocking", "blocking", "increment", "if"]
    );
    let targets: Vec<String> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == LVALUE)
        .map(|node| node.text().to_string())
        .collect();
    assert_eq!(targets, ["$unit::x"; 4]);
    assert!(!Language::Verilog2005
        .parse("module m; initial $unit::x = 1; endmodule")
        .is_ok());
    for (statement, found) in [("$foo::x = 1;", "found `::`"), ("$unit = 1;", "found `=`")] {
        let source = format!("module m; initial {statement} endmodule");
        let parsed = round_trip(&source);
        assert!(parsed.render("test.sv").contains(found), "{statement}");
    }
}

/// `$unit ::` is a `package_scope` (§A.1.9, §3.12.1), which the left-hand
/// side of each assignment admits as it admits `$root .` (A.8.5
/// `variable_lvalue`, A.4.2 `net_lvalue`): the target of a continuous
/// assignment, of `force`, `release`, a procedural `assign` and `deassign`,
/// of `++` and `--`, and of the initialization of a `for` header (A.6.8)
/// reads the same path as at the start of a blocking assignment, and it
/// names the event of `->` and `->>` (A.6.5). `disable` and `defparam` name
/// a block or a parameter that no `package_scope` precedes, and each stays
/// a syntax error.
#[test]
fn unit_scope_names_the_target_of_each_assignment_and_the_event_of_a_trigger() {
    let parsed = ok(concat!(
        "module m;\n",
        "  assign $unit::w = 1;\n",
        "  assign $unit::w[2] = 1, $unit::w[1] = 0;\n",
        "  initial begin\n",
        "    force $unit::x = 3;\n",
        "    release $unit::x;\n",
        "    assign $unit::x = 4;\n",
        "    deassign $unit::x;\n",
        "    ++$unit::x;\n",
        "    --$unit::x;\n",
        "    -> $unit::e;\n",
        "    ->> $unit::e;\n",
        "    for ($unit::i = 0; $unit::i < 2; $unit::i++) ;\n",
        "  end\n",
        "endmodule\n",
    ));
    let statements = initial_statements(&parsed);
    assert_eq!(
        statements
            .iter()
            .map(|stmt| stmt.kind().name())
            .collect::<Vec<_>>(),
        [
            "procd",
            "procd",
            "procd",
            "procd",
            "increment",
            "increment",
            "trigger",
            "trigger",
            "for"
        ]
    );
    let lvalues = |parsed: &iapyx_syntax::Parse| -> Vec<String> {
        parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == LVALUE)
            .map(|node| node.text().to_string())
            .collect()
    };
    assert_eq!(
        lvalues(&parsed),
        [
            "$unit::w",
            "$unit::w[2]",
            "$unit::w[1]",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::i",
            "$unit::i",
        ]
    );
    // Every path, as written: `$unit` is its first segment and a system
    // identifier, as in `$unit::x = 1;`.
    let paths: Vec<String> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == PATH_EXPR)
        .filter_map(ast::PathExpr::cast)
        .map(|path| {
            assert_eq!(path.segments().next(), Some("$unit".to_string()));
            assert_eq!(path.segments().count(), 2);
            assert!(path.is_system());
            path.syntax().text().to_string()
        })
        .collect();
    assert_eq!(
        paths,
        [
            "$unit::w",
            "$unit::w[2]",
            "$unit::w[1]",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::x",
            "$unit::e",
            "$unit::e",
            "$unit::i",
            "$unit::i",
            "$unit::i",
        ]
    );
    for (index, keyword, value) in [
        (0, "force", Some("3")),
        (1, "release", None),
        (2, "assign", Some("4")),
        (3, "deassign", None),
    ] {
        let StmtKind::ProcdAssign(assign) = statements[index].kind() else {
            panic!("{:?}", statements[index].kind())
        };
        assert_eq!(assign.keyword(), Some(keyword));
        assert_eq!(assign.lvalue().unwrap().text(), "$unit::x");
        assert_eq!(
            assign.value().map(|value| value.text().to_string()),
            value.map(str::to_string)
        );
    }
    for (index, operator) in [(4, "++"), (5, "--")] {
        let StmtKind::IncDec(increment) = statements[index].kind() else {
            panic!("{:?}", statements[index].kind())
        };
        assert!(increment.is_prefix());
        assert_eq!(increment.operator(), Some(operator));
        assert_eq!(increment.lvalue().unwrap().text(), "$unit::x");
    }
    for (index, nonblocking) in [(6, false), (7, true)] {
        let StmtKind::Trigger(trigger) = statements[index].kind() else {
            panic!("{:?}", statements[index].kind())
        };
        assert_eq!(trigger.is_nonblocking(), nonblocking);
        let event = trigger.event().unwrap();
        assert_eq!(event.segments().collect::<Vec<_>>(), ["$unit", "e"]);
        assert!(event.is_system());
        assert_eq!(event.selects().count(), 0);
    }
    let StmtKind::For(for_stmt) = statements[8].kind() else {
        panic!("{:?}", statements[8].kind())
    };
    let spec = for_stmt.spec().unwrap();
    assert_eq!(spec.text(), "$unit::i = 0; $unit::i < 2; $unit::i++");
    let initialization = spec
        .descendants()
        .find(|node| node.kind() == BLOCKING_ASSIGN)
        .unwrap();
    let initialization = ast::BlockingAssign::cast(initialization).unwrap();
    assert_eq!(initialization.lvalue().unwrap().text(), "$unit::i");
    assert_eq!(initialization.value().unwrap().text(), "0");

    // A concatenation, an increment of `$unit::i` as the step of a `for`
    // header, an event control, a task called through `$unit`, a system
    // task at the start of a statement and `$unit` alone are read as
    // before; a compound assignment in a `for` step reads the same target.
    let parsed = ok(concat!(
        "module m;\n",
        "  assign {$unit::a, $unit::b} = 2;\n",
        "  initial begin\n",
        "    {$unit::a, $unit::b} = 2;\n",
        "    for (i = 0; i < 2; $unit::i++) ;\n",
        "    for (i = 0; i < 2; $unit::i += 1) ;\n",
        "    @($unit::e) $display(\"x\", $unit::e);\n",
        "    $unit::t(3);\n",
        "    $finish;\n",
        "    $unit;\n",
        "  end\n",
        "endmodule\n",
    ));
    let statements = initial_statements(&parsed);
    assert_eq!(
        statements
            .iter()
            .map(|stmt| stmt.kind().name())
            .collect::<Vec<_>>(),
        ["blocking", "for", "for", "event", "task", "task", "task"]
    );
    assert_eq!(
        lvalues(&parsed),
        [
            "{$unit::a, $unit::b}",
            "{$unit::a, $unit::b}",
            "i",
            "$unit::i",
            "i",
            "$unit::i",
        ]
    );
    let calls: Vec<Vec<String>> = statements[4..]
        .iter()
        .map(|stmt| match stmt.kind() {
            StmtKind::Task(task) => task
                .call()
                .expect("the task enable is a call")
                .callee()
                .unwrap()
                .segments()
                .collect(),
            kind => panic!("{kind:?}"),
        })
        .collect();
    assert_eq!(
        calls,
        [
            vec!["$unit".to_string(), "t".to_string()],
            vec!["$finish".to_string()],
            vec!["$unit".to_string()],
        ]
    );

    // `disable` names a block or a task, `defparam` a parameter and a loop
    // generate construct its genvar by an identifier no `package_scope`
    // precedes (A.6.5, §12.2.1, A.4.2): each is refused at the `$unit`.
    for (source, target) in [
        ("module m; initial disable $unit::b; endmodule", "$unit::b"),
        ("module m; defparam $unit::u.P = 1; endmodule", "$unit::u.P"),
        (
            "module m; for (genvar $unit::i = 0; $unit::i < 2; $unit::i++) begin : g end endmodule",
            "$unit::i",
        ),
        (
            "module m; genvar i; for (i = 0; i < 2; $unit::i++) begin : g end endmodule",
            "$unit::i",
        ),
    ] {
        let parsed = round_trip(source);
        let [diagnostic, ..] = parsed.diagnostics() else {
            panic!("{source}: one diagnostic\n{}", parsed.render("test.sv"))
        };
        assert_eq!(diagnostic.message, "expected a name", "{target}: {source}");
        assert_eq!(
            parsed.syntax().text_at(diagnostic.range),
            "$unit",
            "{source}"
        );
    }
    // A trigger whose event is missing or unscoped is reported at the name.
    for statement in ["-> $unit::;", "-> $unit;", "-> $unit e;"] {
        let parsed = round_trip(&format!("module m; initial {statement} endmodule"));
        assert!(
            parsed.render("test.sv").contains("expected a name"),
            "{statement}: {}",
            parsed.render("test.sv")
        );
    }
    // IEEE 1364-2005 has no `$unit`: read as Verilog-2005 each is a syntax error.
    for item in [
        "assign $unit::w = 1;",
        "initial force $unit::x = 3;",
        "initial release $unit::x;",
        "initial assign $unit::x = 4;",
        "initial deassign $unit::x;",
        "initial ++$unit::x;",
        "initial --$unit::x;",
        "initial -> $unit::e;",
        "initial for ($unit::i = 0; $unit::i < 2; $unit::i++) ;",
    ] {
        let source = format!("module m; {item} endmodule");
        assert!(!Language::Verilog2005.parse(&source).is_ok(), "{item}");
    }
}

/// A hierarchical name that starts at `$root` is read where one that
/// starts with an identifier is the target of a write, or names an event,
/// a block or a task (IEEE 1800-2017 A.9.3 `hierarchical_identifier`, in
/// the `variable_lvalue` of A.8.5, the `event_trigger` of A.6.5, the
/// `disable_statement` and the `subroutine_call_statement` of A.6.9): it
/// is no
/// system task enable, which the `$` of `$root` alone would make it. The
/// `$root` is the first segment of the path.
#[test]
fn root_names_the_target_of_an_assignment_at_the_start_of_a_statement() {
    let parsed = ok(concat!(
        "module leaf; reg [3:0] x, y; wire w; event e; task t; input integer a; endtask endmodule\n",
        "module top; leaf u(); event b; wire [7:0] q;\n",
        "  assign $root.top.u.w = 1;\n",
        "  assign {$root.top.u.x, $root.top.u.y} = 8;\n",
        "  initial begin\n",
        "    $root.top.u.x = 1;\n",
        "    $root.top.u.x <= 2;\n",
        "    force $root.top.u.x = 3;\n",
        "    release $root.top.u.x;\n",
        "    assign $root.top.u.x = 4;\n",
        "    deassign $root.top.u.x;\n",
        "    {$root.top.u.x, $root.top.u.y} = 8;\n",
        "    -> $root.top.e;\n",
        "    ->> $root.top.e;\n",
        "    $root.top.u.t(3);\n",
        "    disable $root.top.b;\n",
        "    $display(\"x\", $root.top.u.x);\n",
        "    $finish;\n",
        "    $stop;\n",
        "  end\n",
        "endmodule\n",
    ));
    let statements = initial_statements(&parsed);
    assert_eq!(
        statements
            .iter()
            .map(|stmt| stmt.kind().name())
            .collect::<Vec<_>>(),
        [
            "blocking",
            "nonblocking",
            "procd",
            "procd",
            "procd",
            "procd",
            "blocking",
            "trigger",
            "trigger",
            "task",
            "disable",
            "task",
            "task",
            "task",
        ]
    );
    let targets = |parsed: &iapyx_syntax::Parse| -> Vec<String> {
        parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == LVALUE)
            .map(|node| node.text().to_string())
            .collect()
    };
    assert_eq!(
        targets(&parsed),
        [
            "$root.top.u.w",
            "{$root.top.u.x, $root.top.u.y}",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "{$root.top.u.x, $root.top.u.y}",
        ]
    );
    // Every path from `$root`, as written and as the view reads it.
    let paths: Vec<(String, Vec<String>)> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == PATH_EXPR)
        .filter_map(ast::PathExpr::cast)
        .filter(|path| {
            path.segments()
                .next()
                .is_some_and(|segment| segment == "$root")
        })
        .map(|path| (path.syntax().text().to_string(), path.segments().collect()))
        .collect();
    assert_eq!(
        paths
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>(),
        [
            "$root.top.u.w",
            "$root.top.u.x",
            "$root.top.u.y",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.y",
            "$root.top.e",
            "$root.top.e",
            "$root.top.u.t",
            "$root.top.b",
            "$root.top.u.x",
        ]
    );
    for (text, segments) in &paths {
        assert_eq!(segments[0], "$root", "{text}");
        assert_eq!(segments.join("."), *text, "{text}");
    }
    let StmtKind::Blocking(plain) = statements[0].kind() else {
        panic!("{:?}", statements[0].kind());
    };
    let target = ast::PathExpr::cast(plain.lvalue().unwrap().expr().unwrap()).unwrap();
    assert_eq!(
        target.segments().collect::<Vec<_>>(),
        ["$root", "top", "u", "x"]
    );
    assert!(target.is_system());
    assert_eq!(target.selects().count(), 0);
    assert_eq!(plain.value().unwrap().text(), "1");
    let StmtKind::ProcdAssign(release) = statements[3].kind() else {
        panic!("{:?}", statements[3].kind());
    };
    assert_eq!(release.keyword(), Some("release"));
    assert_eq!(release.lvalue().unwrap().text(), "$root.top.u.x");
    assert!(release.value().is_none());
    let StmtKind::Blocking(concatenation) = statements[6].kind() else {
        panic!("{:?}", statements[6].kind());
    };
    assert_eq!(
        concatenation.lvalue().unwrap().expr().unwrap().kind(),
        CONCAT
    );
    assert_eq!(concatenation.value().unwrap().text(), "8");
    let StmtKind::Trigger(trigger) = statements[7].kind() else {
        panic!("{:?}", statements[7].kind());
    };
    assert!(!trigger.is_nonblocking());
    assert_eq!(
        trigger.event().unwrap().segments().collect::<Vec<_>>(),
        ["$root", "top", "e"]
    );
    let StmtKind::Trigger(deferred) = statements[8].kind() else {
        panic!("{:?}", statements[8].kind());
    };
    assert!(deferred.is_nonblocking());
    assert_eq!(
        deferred.event().unwrap().segments().collect::<Vec<_>>(),
        ["$root", "top", "e"]
    );
    let StmtKind::Task(call) = statements[9].kind() else {
        panic!("{:?}", statements[9].kind());
    };
    let call = call.call().expect("the task enable is a call");
    assert_eq!(
        call.callee().unwrap().segments().collect::<Vec<_>>(),
        ["$root", "top", "u", "t"]
    );
    let args = |call: &ast::Call| -> Vec<String> {
        call.args()
            .map(|args| args.exprs().map(|arg| arg.text().to_string()).collect())
            .unwrap_or_default()
    };
    assert_eq!(args(&call), ["3"]);
    let StmtKind::Disable(disable) = statements[10].kind() else {
        panic!("{:?}", statements[10].kind());
    };
    assert_eq!(
        disable.target().unwrap().segments().collect::<Vec<_>>(),
        ["$root", "top", "b"]
    );
    // A system task at the start of a statement is a call, as before.
    let calls: Vec<(String, Vec<String>)> = statements[11..]
        .iter()
        .map(|stmt| match stmt.kind() {
            StmtKind::Task(task) => {
                let call = task.call().expect("the task enable is a call");
                (
                    call.callee().unwrap().syntax().text().to_string(),
                    args(&call),
                )
            }
            kind => panic!("{kind:?}"),
        })
        .collect();
    assert_eq!(
        calls,
        [
            (
                "$display".to_string(),
                vec!["\"x\"".to_string(), "$root.top.u.x".to_string()],
            ),
            ("$finish".to_string(), vec![]),
            ("$stop".to_string(), vec![]),
        ]
    );
    // A select, a compound assignment, `++` and `--`, a delay, the
    // initializer and the step of a `for` header (A.6.8) and a `defparam`
    // (§12.2.1) read the same path as without `$root`.
    let parsed = ok(concat!(
        "module leaf; parameter P = 1; reg [3:0] x; endmodule\n",
        "module top; integer i; leaf u();\n",
        "  defparam $root.top.u.P = 3;\n",
        "  initial $root.top.u.x[2] = 1;\n",
        "  initial step: (* keep *) $root.top.u.x += 3;\n",
        "  initial $root.top.u.x++;\n",
        "  initial --$root.top.u.x;\n",
        "  initial if (i) $root.top.u.x <= #1 0;\n",
        "  initial for ($root.top.i = 0; $root.top.i < 2; $root.top.i++) ;\n",
        "endmodule\n",
    ));
    let outer: Vec<Stmt> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == INITIAL)
        .filter_map(ast::Initial::cast)
        .filter_map(|initial| initial.statement())
        .collect();
    assert_eq!(
        outer
            .iter()
            .map(|stmt| stmt.kind().name())
            .collect::<Vec<_>>(),
        [
            "blocking",
            "blocking",
            "increment",
            "increment",
            "if",
            "for"
        ]
    );
    assert_eq!(
        targets(&parsed),
        [
            "$root.top.u.P",
            "$root.top.u.x[2]",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.u.x",
            "$root.top.i",
            "$root.top.i",
        ]
    );
    let selected = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == LVALUE)
        .nth(1)
        .unwrap();
    let selected =
        ast::PathExpr::cast(ast::Lvalue::cast(selected).unwrap().expr().unwrap()).unwrap();
    assert_eq!(
        selected
            .selects()
            .map(|select| select.text().to_string())
            .collect::<Vec<_>>(),
        ["[2]"]
    );
    // IEEE 1364-2005 has no `$root`: read as Verilog-2005 each form is
    // refused, as a system task enable followed by what it does not take.
    for item in [
        "assign $root.top.u.w = 1;",
        "initial $root.top.u.x = 1;",
        "initial $root.top.u.x <= 2;",
        "initial force $root.top.u.x = 3;",
        "initial release $root.top.u.x;",
        "initial assign $root.top.u.x = 4;",
        "initial deassign $root.top.u.x;",
        "initial -> $root.top.e;",
        "initial $root.top.u.t(3);",
        "initial disable $root.top.b;",
        "initial $root.top.u.x++;",
        "initial for ($root.top.i = 0; $root.top.i < 2; $root.top.i = $root.top.i + 1) ;",
    ] {
        let source = format!("module m; {item} endmodule");
        assert!(!Language::Verilog2005.parse(&source).is_ok(), "{item}");
    }
    // `$root` alone is a system task enable, and the `.` of the path takes a name.
    for (statement, found) in [
        ("$root = 1;", "found `=`"),
        ("$root. = 1;", "expected a name"),
        ("$root.top = 1;", "none"),
    ] {
        let source = format!("module m; initial {statement} endmodule");
        let parsed = round_trip(&source);
        assert_eq!(parsed.is_ok(), found == "none", "{statement}");
        if found != "none" {
            assert!(parsed.render("test.sv").contains(found), "{statement}");
        }
    }
}

/// The block or the task a `disable` statement names is a
/// `hierarchical_identifier` (IEEE 1800-2017 A.6.5, A.9.3; IEEE 1364-2005
/// A.6.5, A.9.3): every name but the last takes a `constant_bit_select`,
/// so `disable a[1].b;` names the block `b` of one element of an array of
/// instances, from `$root` in IEEE 1800. The select is a node of the path,
/// after the name it selects. No select follows the last name: it is
/// reported where it is written and kept in the tree, and the statement
/// after is read on its own. `$unit ::` opens no such name, which the test
/// of the compilation-unit scope pins.
#[test]
fn a_disable_names_an_element_of_an_array_of_instances_through_its_select() {
    // The target of each `disable` in the tree, in order.
    let targets = |parsed: &iapyx_syntax::Parse| -> Vec<ast::PathExpr> {
        parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == DISABLE_STMT)
            .filter_map(ast::DisableStmt::cast)
            .map(|disable| disable.target().expect("the `disable` names a target"))
            .collect()
    };
    let segments = |parsed: &iapyx_syntax::Parse| -> Vec<Vec<String>> {
        targets(parsed)
            .iter()
            .map(|target| target.segments().collect())
            .collect()
    };
    let selects = |parsed: &iapyx_syntax::Parse| -> Vec<Vec<String>> {
        targets(parsed)
            .iter()
            .map(|target| {
                target
                    .selects()
                    .map(|select| select.text().to_string())
                    .collect()
            })
            .collect()
    };
    let parsed = ok(concat!(
        "module leaf; integer c; initial begin : b forever begin c = c + 1; #5; end end endmodule\n",
        "module mid; leaf a[1:0](); initial begin : b c = 1; end endmodule\n",
        "module top; leaf a[1:0](); mid m[1:0]();\n",
        "  initial begin\n",
        "    disable a[1].b;\n",
        "    disable $root.a[1].b;\n",
        "    disable m[2 * 1].a[0].b;\n",
        "    disable a[1].b ;\n",
        "    disable b;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        targets(&parsed)
            .iter()
            .map(|target| target.syntax().text())
            .collect::<Vec<_>>(),
        ["a[1].b", "$root.a[1].b", "m[2 * 1].a[0].b", "a[1].b", "b"]
    );
    assert_eq!(
        segments(&parsed),
        [
            vec!["a", "b"],
            vec!["$root", "a", "b"],
            vec!["m", "a", "b"],
            vec!["a", "b"],
            vec!["b"],
        ]
    );
    assert_eq!(
        selects(&parsed),
        [
            vec!["[1]"],
            vec!["[1]"],
            vec!["[2 * 1]", "[0]"],
            vec!["[1]"],
            vec![],
        ]
    );
    let kinds = |node: &SyntaxNode| -> Vec<SyntaxKind> {
        node.children_with_tokens()
            .map(|element| element.kind())
            .filter(|kind| !kind.is_trivia())
            .collect()
    };
    let paths = targets(&parsed);
    assert_eq!(
        kinds(paths[0].syntax()),
        [PATH_NAME, SELECT, DOT, PATH_NAME]
    );
    assert_eq!(
        kinds(paths[2].syntax()),
        [PATH_NAME, SELECT, DOT, PATH_NAME, SELECT, DOT, PATH_NAME]
    );
    assert!(paths[1].is_system());
    assert!(!paths[0].is_system());

    // Read as Verilog-2005 the select is read the same way; `$root` is of
    // IEEE 1800 alone.
    let verilog = concat!(
        "module leaf; integer c; endmodule\n",
        "module top; leaf a[1:0](); initial disable a[1].b; endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(verilog);
    assert!(parsed.is_ok(), "{}", parsed.render("test.v"));
    assert_eq!(
        parsed.syntax().text(),
        verilog,
        "the tree does not round-trip"
    );
    assert_eq!(segments(&parsed), [vec!["a", "b"]]);
    assert_eq!(selects(&parsed), [vec!["[1]"]]);
    assert!(!Language::Verilog2005
        .parse("module top; leaf a[1:0](); initial disable $root.a[1].b; endmodule")
        .is_ok());

    // A select after the last name is reported once, at its `[`, and stays
    // in the tree: the name before it is not read as the block.
    let refused = |statement: &str| {
        format!(
            concat!(
                "module leaf; integer c; endmodule\n",
                "module top; leaf a[1:0]();\n",
                "  initial begin\n",
                "    {statement}\n",
                "    c = 1;\n",
                "  end\n",
                "endmodule\n",
            ),
            statement = statement
        )
    };
    let reported = |source: &str| {
        let (line, column) = position(source, "[0]");
        format!(
            "test.sv:{line}:{column}: error: the name of a block or a task a `disable` \
             names takes no select after it\n"
        )
    };
    for (statement, target) in [
        ("disable b[0];", "b[0]"),
        ("disable a[1].b[0];", "a[1].b[0]"),
        ("disable b[0][1];", "b[0][1]"),
        ("disable $root.a[1].b[0];", "$root.a[1].b[0]"),
    ] {
        let source = refused(statement);
        let parsed = round_trip(&source);
        assert_eq!(parsed.render("test.sv"), reported(&source), "{statement}");
        let statements = initial_statements(&parsed);
        assert_eq!(
            statements
                .iter()
                .map(|stmt| stmt.kind().name())
                .collect::<Vec<_>>(),
            ["disable", "blocking"],
            "{statement}"
        );
        assert!(
            statements[0].syntax().child_node(ERROR).is_none(),
            "{statement}"
        );
        let paths = targets(&parsed);
        assert_eq!(paths.len(), 1, "{statement}");
        assert_eq!(paths[0].syntax().text(), target, "{statement}");
        // The select reported is the first after the last name.
        let [diagnostic, ..] = parsed.diagnostics() else {
            panic!("{statement}: one diagnostic\n{}", parsed.render("test.sv"))
        };
        assert_eq!(
            parsed.syntax().text_at(diagnostic.range),
            "[",
            "{statement}"
        );
        let names = paths[0]
            .syntax()
            .descendants()
            .filter(|node| node.kind() == PATH_NAME);
        let last_name = names.last().expect("a name").text_range().end;
        let after = paths[0]
            .selects()
            .find(|select| select.text_range().start >= last_name)
            .unwrap_or_else(|| panic!("{statement}: a select after the last name"));
        assert_eq!(
            after.text_range().start,
            diagnostic.range.start,
            "{statement}"
        );
    }
    // Read as Verilog-2005, the same.
    let source = refused("disable a[1].b[0];");
    let parsed = Language::Verilog2005.parse(&source);
    assert_eq!(parsed.render("test.sv"), reported(&source));
}

/// The select a name but the last of the `hierarchical_identifier` a
/// `disable` names takes is a `constant_bit_select` (IEEE 1800-2017 A.9.3;
/// IEEE 1364-2005 A.9.3): one index, `a[1]`, which names one element of an
/// array of instances. A part-select before a `.`, `disable a[1:0].b;`,
/// names no element and is a syntax error at its `[`, read as IEEE 1800 as
/// Verilog-2005, in any name of the path but the last and from `$root`.
/// Icarus Verilog 13.0 and Verilator 5.054 refuse each form. The select
/// stays in the tree and the statement is read on. A `:` inside the index
/// of a bit-select, `a[q ? 1 : 0].b`, is part of the index, not of the
/// select: Icarus Verilog 13.0 reads those.
#[test]
fn a_part_select_before_a_dot_in_the_target_of_a_disable_is_a_syntax_error() {
    let source = |statement: &str| {
        format!(
            concat!(
                "module leaf; integer c; endmodule\n",
                "module top; leaf a[0:1](); localparam integer q = 1;\n",
                "  initial begin\n",
                "    {statement}\n",
                "    c = 1;\n",
                "  end\n",
                "endmodule\n",
            ),
            statement = statement
        )
    };
    let message =
        "a select before a `.` in the target of a `disable` takes one index, not a part-select";
    // Each statement, the target it names and the part-select reported,
    // which the source holds in the statement alone.
    let refused = [
        ("disable a[1:0].b;", "a[1:0].b", "[1:0]"),
        ("disable a[0+:2].b;", "a[0+:2].b", "[0+:2]"),
        ("disable a[1-:2].b;", "a[1-:2].b", "[1-:2]"),
        ("disable $root.a[1:0].b;", "$root.a[1:0].b", "[1:0]"),
        ("disable a[1].a[1:0].b;", "a[1].a[1:0].b", "[1:0]"),
        ("disable a[1:0].b.c;", "a[1:0].b.c", "[1:0]"),
        ("disable a[1][1:0].b;", "a[1][1:0].b", "[1:0]"),
        ("disable a [ 1 : 0 ] . b;", "a [ 1 : 0 ] . b", "[ 1 : 0 ]"),
    ];
    let reported = |source: &str, part_select: &str| {
        let (line, column) = position(source, part_select);
        format!("test.sv:{line}:{column}: error: {message}\n")
    };
    for (statement, target, part_select) in refused {
        let source = source(statement);
        let parsed = round_trip(&source);
        assert_eq!(
            parsed.render("test.sv"),
            reported(&source, part_select),
            "{statement}"
        );
        let statements = initial_statements(&parsed);
        assert_eq!(
            statements
                .iter()
                .map(|stmt| stmt.kind().name())
                .collect::<Vec<_>>(),
            ["disable", "blocking"],
            "{statement}"
        );
        let [disable, ..] = &statements[..] else {
            panic!("{statement}: a statement")
        };
        assert!(disable.syntax().child_node(ERROR).is_none(), "{statement}");
        let StmtKind::Disable(path) = disable.kind() else {
            panic!("{statement}: the statement is a `disable`")
        };
        assert_eq!(
            path.target()
                .expect("the `disable` names a target")
                .syntax()
                .text(),
            target,
            "{statement}"
        );
        let [diagnostic] = parsed.diagnostics() else {
            panic!("{statement}: one diagnostic\n{}", parsed.render("test.sv"))
        };
        assert_eq!(
            parsed.syntax().text_at(diagnostic.range),
            "[",
            "{statement}"
        );
    }

    // Read as Verilog-2005, the same; `$root` is of IEEE 1800 alone.
    for (statement, _, part_select) in refused
        .into_iter()
        .filter(|(statement, _, _)| !statement.contains("$root"))
    {
        let source = source(statement);
        let parsed = Language::Verilog2005.parse(&source);
        assert_eq!(
            parsed.render("test.sv"),
            reported(&source, part_select),
            "{statement}"
        );
    }

    // A `:` inside the index is the index's own: a conditional operator, a
    // select of a name that stands in the index, and a part-select of one.
    for statement in [
        "disable a[q ? 1 : 0].b;",
        "disable a[q[1:0]].b;",
        "disable a[q[0]].b;",
        "disable a[1 + 1].b;",
        "disable a[1].b;",
    ] {
        ok(&source(statement));
    }
}

/// A method is called on a `primary` (IEEE 1800-2017 A.8.2
/// `method_call_root`), and the `select` of a `primary` ends in a
/// part-select range (A.8.4): a slice of an unpacked array is an unpacked
/// array (§7.4.6), which the array methods take (§7.12). So in an
/// expression, an assignment target and any other name `path_segments`
/// reads, `q[1:2].sum()` is read as IEEE 1800 and the parser reports
/// nothing, whatever name resolution makes of the method. Icarus Verilog
/// 13.0 reads the slice and refuses the method; Verilator 5.054 makes the
/// slice a syntax error. IEEE 1364-2005 has no method call: read as
/// Verilog-2005, a `.` after a select continues a hierarchy, whose names
/// take one index (A.9.3), and a part-select before a `.`, with `:`,
/// `+:` and `-:` alike, is a syntax error at its `[`. The select stays in
/// the tree and the statement is read on. Icarus Verilog 13.0 `-g2005`
/// reads the slice and refuses the method; Verilator 5.054
/// `--language 1364-2005` gives its syntax error. One index before a `.`,
/// a `:` inside an index and a part-select after the last name are read as
/// before.
#[test]
fn a_part_select_before_a_dot_is_a_method_receiver_in_ieee_1800_and_an_error_as_verilog_2005() {
    let message =
        "read as Verilog-2005, a select before a `.` in a name takes one index, not a part-select";
    let reported = |source: &str, part_select: &str| {
        let (line, column) = position(source, part_select);
        format!("test.v:{line}:{column}: error: {message}\n")
    };
    let verilog = |statement: &str| {
        format!(
            concat!(
                "module leaf; reg [3:0] b; endmodule\n",
                "module top; leaf a[0:1](); integer q[0:3]; integer s;\n",
                "  initial begin\n",
                "    {statement}\n",
                "    s = 1;\n",
                "  end\n",
                "endmodule\n",
            ),
            statement = statement
        )
    };

    // Read as IEEE 1800, in each form of the range and of the call: the
    // slice is a select of the path whose last segment names the method.
    let source = |expression: &str| {
        format!("module top;\n  int q[4];\n  int s;\n  initial s = {expression};\nendmodule\n")
    };
    for (expression, range, method, call, with) in [
        ("q[1:2].sum()", "[1:2]", "sum", true, false),
        ("q[1+:2].sum()", "[1+:2]", "sum", true, false),
        ("q[1-:2].sum()", "[1-:2]", "sum", true, false),
        ("q[1:2].size()", "[1:2]", "size", true, false),
        ("q[1:2].sum", "[1:2]", "sum", false, false),
        ("q[1:2].sum() with (item > 0)", "[1:2]", "sum", true, true),
    ] {
        let parsed = ok(&source(expression));
        let path = ast::PathExpr::cast(
            parsed
                .syntax()
                .descendants()
                .find(|node| {
                    node.kind() == PATH_EXPR && node.text() == format!("q{range}.{method}")
                })
                .unwrap_or_else(|| panic!("no path of the slice in {expression}")),
        )
        .unwrap();
        assert_eq!(
            path.segments().collect::<Vec<_>>(),
            ["q", method],
            "{expression}"
        );
        assert_eq!(
            path.selects()
                .map(|select| select.text().to_string())
                .collect::<Vec<_>>(),
            [range],
            "{expression}"
        );
        assert_eq!(
            parsed
                .syntax()
                .descendants()
                .filter(|node| node.kind() == CALL)
                .count(),
            usize::from(call),
            "{expression}"
        );
        assert_eq!(
            parsed
                .syntax()
                .descendants()
                .any(|node| node.kind() == WITH_CLAUSE),
            with,
            "{expression}"
        );
    }

    // Each statement, the name it reads and the part-select reported,
    // which the source holds in the statement alone.
    let refused = [
        ("s = q[1:2].r;", "q[1:2].r", "[1:2]"),
        ("s = q[1+:2].r;", "q[1+:2].r", "[1+:2]"),
        ("s = q[1-:2].r;", "q[1-:2].r", "[1-:2]"),
        ("s = q[1:2].f();", "q[1:2].f", "[1:2]"),
        ("q[1:2].r = 1;", "q[1:2].r", "[1:2]"),
        ("s = a[1].a[1:0].b;", "a[1].a[1:0].b", "[1:0]"),
        ("s = a[1:0].b.c;", "a[1:0].b.c", "[1:0]"),
        ("s = a[1][1:0].b;", "a[1][1:0].b", "[1:0]"),
        ("s = a [ 1 : 0 ] . b;", "a [ 1 : 0 ] . b", "[ 1 : 0 ]"),
    ];
    for (statement, name, part_select) in refused {
        let source = verilog(statement);
        let parsed = Language::Verilog2005.parse(&source);
        assert_eq!(
            parsed.render("test.v"),
            reported(&source, part_select),
            "{statement}"
        );
        assert_eq!(
            parsed.syntax().text(),
            source,
            "{statement}: the tree does not round-trip"
        );
        let statements = initial_statements(&parsed);
        assert_eq!(
            statements
                .iter()
                .map(|stmt| stmt.kind().name())
                .collect::<Vec<_>>(),
            ["blocking", "blocking"],
            "{statement}"
        );
        assert!(
            statements[0]
                .syntax()
                .descendants()
                .any(|node| node.kind() == PATH_EXPR && node.text() == name),
            "{statement}: the name stays in the tree"
        );
        let [diagnostic] = parsed.diagnostics() else {
            panic!("{statement}: one diagnostic\n{}", parsed.render("test.v"))
        };
        assert_eq!(
            parsed.syntax().text_at(diagnostic.range),
            "[",
            "{statement}"
        );

        // Read as IEEE 1800, the same text reports nothing.
        ok(&source);
    }

    // A `defparam` names its parameter through the same reader.
    let source = concat!(
        "module leaf; parameter p = 1; endmodule\n",
        "module top; leaf a[0:1](); defparam a[1:0].p = 1; endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(source);
    assert_eq!(parsed.render("test.v"), reported(source, "[1:0]"));
    assert_eq!(parsed.syntax().text(), source);
    ok(source);

    // One index before a `.`, a `:` inside an index and a part-select
    // after the last name are read as before.
    for statement in [
        "s = a[1].b;",
        "s = a[q[1:0]].b;",
        "s = a[q[0]].b;",
        "s = a[q ? 1 : 0].b;",
        "s = q[1:2];",
        "s = q[1+:2];",
        "s = a[1].b[3:0];",
        "s = a[1].b[0+:2];",
    ] {
        let source = verilog(statement);
        let parsed = Language::Verilog2005.parse(&source);
        assert!(parsed.is_ok(), "{statement}\n{}", parsed.render("test.v"));
        assert_eq!(
            parsed.syntax().text(),
            source,
            "{statement}: the tree does not round-trip"
        );
    }
}

#[test]
fn a_statement_that_opens_with_a_parenthesis_is_reported_once() {
    // A.8.5 gives no left-hand side in parentheses, and no member of one:
    // `(a) = 1;` and `(v).a = 1;` are no `blocking_assignment` (A.6.2).
    // Each form is one flat error node up to its `;`, reported once at its
    // `(`, and the statement after it parses on its own. A method called on
    // the parentheses is a statement, which
    // `a_method_called_on_a_parenthesized_receiver_is_a_statement` reads.
    let member = "a member of a parenthesized expression is not a left-hand side";
    let lvalue = "a parenthesized expression is not a left-hand side";
    let bare = "a parenthesized expression is not a statement";
    let cases = [
        ("(v).a = 1;", member),
        ("(make()).x = 1;", member),
        ("((v)).a = 1;", member),
        ("(v.a).b = 1;", member),
        ("(make().x).y = 1;", member),
        ("(v).a.b = 1;", member),
        ("(v).a[0] = 1;", member),
        ("(c).x = 1;", member),
        ("(v).a <= 1;", member),
        ("(v).a <= #1 1;", member),
        ("(v).a += 1;", member),
        ("(v).a++;", member),
        ("(v).a--;", member),
        ("(v).m() = 1;", member),
        ("(a) = 1;", lvalue),
        ("(a) <= #1 1;", lvalue),
        ("(a) += 1;", lvalue),
        ("(a)++;", lvalue),
        ("(a)--;", lvalue),
        ("((a)) = 1;", lvalue),
        ("({a, b}) = 2;", lvalue),
        ("(a[0]) = 1;", lvalue),
        ("(a);", bare),
        ("(a) (b);", "expected a statement, found `(`"),
        ("(a;", "expected a statement, found `(`"),
        ("(v)[3:0] = 1;", "expected a statement, found `(`"),
        ("(a : a : a).m = 1;", member),
        ("((a) = 1).m();", "expected a statement, found `(`"),
        ("(v ? v : v).a = 1;", member),
    ];
    for (statement, message) in cases {
        let source = format!(
            "module m;\n  int a, b;\n  initial begin\n    setup();\n    {statement}\n    next();\n  end\nendmodule\n"
        );
        let parsed = round_trip(&source);
        let (line, column) = position(&source, statement);
        assert_eq!(
            parsed.render("test.sv"),
            format!("test.sv:{line}:{column}: error: {message}\n"),
            "{statement}"
        );
        let statements = initial_statements(&parsed);
        assert_eq!(
            statements
                .iter()
                .map(|stmt| stmt.kind().name())
                .collect::<Vec<_>>(),
            ["task", "unclassified", "task"],
            "{statement}"
        );
        assert_eq!(statements[0].syntax().text(), "setup();");
        let error = statements[1].syntax().child_node(ERROR).unwrap();
        assert_eq!(error.text(), statement, "{statement}");
        // The constructs read inside the statement leave no node of their
        // own: the error node holds its tokens and nothing else.
        assert!(error.children().next().is_none(), "{statement}");
        assert_eq!(statements[2].syntax().text(), "next();");
    }
    // Read as Verilog-2005 the statement is reported the same way.
    let source =
        "module m;\n  reg a;\n  initial begin\n    (a) = 1;\n    a = 2;\n  end\nendmodule\n";
    let parsed = Language::Verilog2005.parse(source);
    assert_eq!(
        parsed.syntax().text(),
        source,
        "the tree does not round-trip"
    );
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:4:5: error: a parenthesized expression is not a left-hand side\n"
    );
    assert_eq!(node(&parsed, ERROR).text(), "(a) = 1;");
    assert_eq!(node(&parsed, BLOCKING_ASSIGN).text(), "a = 2;");
    let source = "module m; initial (v).a = 1; endmodule";
    let parsed = Language::Verilog2005.parse(source);
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:1:19: error: expected a statement, found `(`\n"
    );
    // A label, an attribute instance and a statement header come before it,
    // and without its `;` the statement ends at the closer that follows.
    for (body, after) in [
        ("lbl: (a) = 1;", "unclassified"),
        ("(* keep *) (a) = 1;", "unclassified"),
        ("if (a) (a) = 1; else a = 0;", "if"),
        ("begin (a) = 1; a = 2; end", "seq"),
        ("begin (a) = 1 end", "seq"),
        ("(a) = 1", "unclassified"),
    ] {
        let source = format!("module m;\n  int a;\n  initial {body}\nendmodule\n");
        let parsed = round_trip(&source);
        let (line, column) = position(&source, "(a) = 1");
        assert_eq!(
            parsed.render("test.sv"),
            format!(
                "test.sv:{line}:{column}: error: a parenthesized expression is not a left-hand side\n"
            ),
            "{body}"
        );
        let initial = ast::Initial::cast(node(&parsed, INITIAL)).unwrap();
        assert_eq!(initial.statement().unwrap().kind().name(), after, "{body}");
    }
    // Without its `;` the statement ends before the closer that follows,
    // which still closes its own construct.
    for (source, kind, closer) in [
        (
            "module m;\n  int a;\n  initial (a) = 1\nendmodule\n",
            MODULE_DECL,
            KW_endmodule,
        ),
        (
            "module m;\n  function void f();\n    int a;\n    (a) = 1\n  endfunction\nendmodule\n",
            FUNCTION_DECL,
            KW_endfunction,
        ),
        (
            "module m;\n  task t();\n    int a;\n    (v).a = 1\n  endtask\nendmodule\n",
            TASK_DECL,
            KW_endtask,
        ),
    ] {
        let parsed = round_trip(source);
        assert_eq!(
            parsed.diagnostics().len(),
            1,
            "{source}\n{}",
            parsed.render("test.sv")
        );
        assert!(closes_with(&node(&parsed, kind), closer), "{source}");
    }
    let source =
        "module m;\n  function void f();\n    int a;\n    (a) = 1;\n    a = 2;\n  endfunction\nendmodule\n";
    let parsed = round_trip(source);
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:4:5: error: a parenthesized expression is not a left-hand side\n"
    );
    assert_eq!(node(&parsed, BLOCKING_ASSIGN).text(), "a = 2;");
    ok(concat!(
        "module m;\n",
        "  int a;\n",
        "  initial begin\n",
        "    a = (a + 1) * 2;\n",
        "    void'(f(a));\n",
        "    task1((a));\n",
        "  end\n",
        "endmodule\n"
    ));
}

#[test]
fn consecutive_parenthesized_statements_each_have_one_error_node() {
    let parsed = round_trip(concat!(
        "module m; initial begin\n",
        "  a = 0;\n",
        "  (c).m();\n",
        "  (v).a = 1;\n",
        "  (a) = 1;\n",
        "  next();\n",
        "end endmodule",
    ));
    assert_eq!(
        parsed.render("test.sv"),
        concat!(
            "test.sv:4:3: error: a member of a parenthesized expression is not a left-hand side\n",
            "test.sv:5:3: error: a parenthesized expression is not a left-hand side\n",
        )
    );
    let statements = initial_statements(&parsed);
    assert_eq!(statements.len(), 5);
    for (stmt, (kind, text)) in statements.iter().zip([
        (BLOCKING_ASSIGN, "a = 0;"),
        (TASK_ENABLE, "(c).m();"),
        (ERROR, "(v).a = 1;"),
        (ERROR, "(a) = 1;"),
        (TASK_ENABLE, "next();"),
    ]) {
        assert_eq!(stmt.syntax().child_node(kind).unwrap().text(), text);
    }
    let call = statements[1].syntax().child_node(TASK_ENABLE).unwrap();
    assert_eq!(call.child_node(MEMBER_EXPR).unwrap().text(), "(c).m()");
}

/// A method called on a receiver in parentheses is a subroutine call
/// statement (IEEE 1800 A.6.9): the `method_call` of A.8.2 takes any
/// `primary` for its root, and a parenthesized expression is one (A.8.4),
/// so `(c).m();` at the start of a statement is read as a statement that
/// starts with a name is, a task enable whose call is the member the
/// parentheses are the receiver of. The argument list of a method call is
/// optional (A.8.2), so `(c).m;` is read the same way: syntax does not
/// tell a method from a member that is none, which is decided after
/// parsing. The references part on the form as they do on a member after
/// parentheses in an expression: Verilator 5.054 reads `(c).m();`, but
/// rejects a conditional when resolving the member. Icarus Verilog 13.0
/// reports a syntax error for both receivers.
#[test]
fn a_method_called_on_a_parenthesized_receiver_is_a_statement() {
    let parsed = ok(concat!(
        "class C; int x; function void m(); endfunction endclass\n",
        "function C make(); make = new; endfunction\n",
        "module top;\n",
        "  C a, b, c, d; bit p;\n",
        "  initial begin\n",
        "    (c).m();\n",
        "    (p ? c : d).m();\n",
        "    (a:b:c).m();\n",
        "    (p ? a : b : c : d).m();\n",
        "    ((c)).m();\n",
        "    (make()).m();\n",
        "    (c).m;\n",
        "    (c).randomize() with { x == 1; };\n",
        "    (c).randomize() with { if (x) x == 1; else x == 2; };\n",
        "  end\n",
        "endmodule\n",
    ));
    // Each statement is a task enable whose call is the member, the
    // parentheses its receiver, as the member is in an expression.
    let forms = [
        ("(c).m();", "(c)", "m", true, false),
        ("(p ? c : d).m();", "(p ? c : d)", "m", true, false),
        ("(a:b:c).m();", "(a:b:c)", "m", true, false),
        (
            "(p ? a : b : c : d).m();",
            "(p ? a : b : c : d)",
            "m",
            true,
            false,
        ),
        ("((c)).m();", "((c))", "m", true, false),
        ("(make()).m();", "(make())", "m", true, false),
        ("(c).m;", "(c)", "m", false, false),
        (
            "(c).randomize() with { x == 1; };",
            "(c)",
            "randomize",
            true,
            true,
        ),
        (
            "(c).randomize() with { if (x) x == 1; else x == 2; };",
            "(c)",
            "randomize",
            true,
            true,
        ),
    ];
    let statements = initial_statements(&parsed);
    assert_eq!(statements.len(), forms.len());
    for (stmt, (text, receiver, name, args, with)) in statements.iter().zip(forms) {
        let StmtKind::Task(task) = stmt.kind() else {
            panic!("{text} is {:?}", stmt.kind());
        };
        assert_eq!(task.syntax().text(), text);
        assert!(closes_with(task.syntax(), SEMI), "{text}");
        let call = task.syntax().child_node(MEMBER_EXPR).unwrap();
        assert_eq!(call.text(), text.trim_end_matches(';'));
        let member = ast::MemberExpr::cast(call).unwrap();
        let value = member.receiver().unwrap();
        assert_eq!(value.text(), receiver, "{text}");
        assert!(matches!(value, Expr::Node(ExprKind::Paren(_))), "{text}");
        if receiver == "(a:b:c)" {
            let mintypmax = value.node().unwrap().child_node(MIN_TYP_MAX).unwrap();
            assert_eq!(mintypmax.text(), "a:b:c");
        }
        assert_eq!(member.name(), Some(name), "{text}");
        assert_eq!(member.args().is_some(), args, "{text}");
        assert_eq!(
            member.syntax().child_node(WITH_CLAUSE).is_some(),
            with,
            "{text}"
        );
    }

    // Wherever a statement stands: after a label, after an attribute
    // instance, in either branch of an `if`, as the body of a `for`, in a
    // `fork` block, in a task and in a function.
    let parsed = ok(concat!(
        "module top;\n",
        "  C c;\n",
        "  int p;\n",
        "  task t; begin lbl: (c).m(); (* keep *) (c).m(); end endtask\n",
        "  function int f; fork (c).m(); join_none return 1; endfunction\n",
        "  initial if (p) (c).m(); else (c).m();\n",
        "  initial for (int i = 0; i < 2; i++) (c).m();\n",
        "endmodule\n",
    ));
    let calls: Vec<SyntaxNode> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == TASK_ENABLE && node.child_node(MEMBER_EXPR).is_some())
        .collect();
    assert_eq!(calls.len(), 6, "{calls:?}");
    assert!(calls.iter().all(|call| call.text() == "(c).m();"));
    let labeled: Vec<SyntaxNode> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == STMT)
        .collect();
    assert!(labeled.iter().any(|stmt| stmt.text() == "lbl: (c).m();"));

    // The tree round-trips with comments and white space in the receiver,
    // before the member and before the argument list.
    ok(concat!(
        "module top; C c; initial begin\n",
        "  ( /* the handle */ c )\n",
        "    .m /* the call */ ();\n",
        "  (c) .m (* keep *) (1);\n",
        "end endmodule\n",
    ));

    // Neither called to its `;` nor assigned to, the member keeps what a
    // statement that starts with a name reports.
    for call in ["(c).m()", "c.m()"] {
        let source = format!("module m; initial begin\n  {call} + 1;\n  next();\nend endmodule\n");
        let parsed = round_trip(&source);
        let (line, column) = position(&source, "+");
        assert_eq!(
            parsed.render("test.sv"),
            format!("test.sv:{line}:{column}: error: expected `;`, found `+`\n"),
            "{call}"
        );
    }

    // Read as Verilog-2005, which has no member access, the statement is
    // not one.
    let source = "module m;\n  initial begin\n    (c).m();\n    next();\n  end\nendmodule\n";
    let parsed = Language::Verilog2005.parse(source);
    let (line, column) = position(source, "(c).m();");
    assert_eq!(
        parsed.render("test.sv"),
        format!("test.sv:{line}:{column}: error: expected a statement, found `(`\n")
    );
}

#[test]
fn a_parenthesized_statement_without_its_semicolon_leaves_the_else_branch() {
    let parsed = round_trip("module m; initial if (p)\n  (a) = 1 else b = 2; endmodule");
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:2:3: error: a parenthesized expression is not a left-hand side\n"
    );
    let conditional = ast::IfStmt::cast(node(&parsed, IF_STMT)).unwrap();
    let then_branch = conditional.then_branch().unwrap();
    assert_eq!(
        then_branch.syntax().child_node(ERROR).unwrap().text(),
        "(a) = 1"
    );
    let else_branch = conditional.else_branch().unwrap();
    assert_eq!(
        else_branch
            .syntax()
            .child_node(BLOCKING_ASSIGN)
            .unwrap()
            .text(),
        "b = 2;"
    );
}

#[test]
fn a_unit_scoped_task_rejects_a_parameterized_type_as_an_argument() {
    let parsed = round_trip(concat!(
        "class C #(type T = int); endclass\n",
        "task automatic t(input int value); endtask\n",
        "module top; initial $unit::t(C#(int)); endmodule\n",
    ));
    let diagnostic = parsed.render("test.sv");
    assert!(diagnostic.contains("found `#`"), "{diagnostic}");
}

#[test]
fn a_unit_scoped_call_in_an_expression_preserves_its_type_argument() {
    let parsed = ok(concat!(
        "class C #(type T = int); endclass\n",
        "function automatic int f(input int v); return v; endfunction\n",
        "module top; int y; initial y = $unit::f(C#(int)); endmodule\n",
    ));
    let call = node(&parsed, BLOCKING_ASSIGN).descendant(CALL).unwrap();
    let arg = call.descendant(ARG).unwrap();
    assert_eq!(arg.descendant(DATA_TYPE).unwrap().text(), "C#(int)");
}

#[test]
fn a_fork_reports_its_own_join_kind() {
    let parsed = ok("module dut; initial fork begin end fork ; join_any join_none endmodule");
    let block = ast::ParBlock::cast(node(&parsed, PAR_BLOCK)).unwrap();
    assert_eq!(block.join_kind(), Some("join_none"));
    let nested = block.statements().nth(1).unwrap();
    let StmtKind::Par(nested) = nested.kind() else {
        panic!("expected a nested fork");
    };
    assert_eq!(nested.join_kind(), Some("join_any"));
}

#[test]
fn assignment_pattern_values_exclude_their_keys() {
    for (pattern, keys, expected_values) in [
        ("'{0:10, 1:20}", [Some("0"), Some("1")], ["10", "20"]),
        ("'{10, 20}", [None, None], ["10", "20"]),
        ("'{1 ? 10 : 0, 20}", [None, None], ["1 ? 10 : 0", "20"]),
        (
            "'{default:10, int:20}",
            [Some("default"), None],
            ["10", "20"],
        ),
        (
            "'{int'(1):10, byte'(n) + 1:20}",
            [Some("int'(1)"), Some("byte'(n) + 1")],
            ["10", "20"],
        ),
        // An index is an expression, as a member's name is a name: one that
        // starts with a name does not end with it (§10.9.1).
        ("'{n+1:10, n:20}", [Some("n+1"), Some("n")], ["10", "20"]),
        (
            "'{$unit::C::I + 1:10, pkg::f(2):20}",
            [Some("$unit::C::I + 1"), Some("pkg::f(2)")],
            ["10", "20"],
        ),
        (
            "'{$unit::C::I[0 +: 2]:10, pkg::T'(1):20}",
            [Some("$unit::C::I[0 +: 2]"), Some("pkg::T'(1)")],
            ["10", "20"],
        ),
        (
            "'{$unit::C#(int)::I + 1:10, pkg::C#(int):20}",
            [Some("$unit::C#(int)::I + 1"), Some("pkg::C#(int)")],
            ["10", "20"],
        ),
        (
            "'{a[0]:10, f(n):20}",
            [Some("a[0]"), Some("f(n)")],
            ["10", "20"],
        ),
        (
            "'{n ? 1 : 2:10, n == 1:20}",
            [Some("n ? 1 : 2"), Some("n == 1")],
            ["10", "20"],
        ),
    ] {
        let parsed = ok(&format!(
            "module dut; int a[2]; initial a = {pattern}; endmodule"
        ));
        let pattern = ast::AssignPattern::cast(node(&parsed, ASSIGN_PATTERN)).unwrap();
        let items: Vec<_> = pattern.items().collect();
        let values: Vec<_> = pattern.values().collect();
        assert_eq!(
            items
                .iter()
                .map(ast::PatternItem::key_text)
                .collect::<Vec<_>>(),
            keys
        );
        assert_eq!(
            items
                .iter()
                .map(|item| item.value().unwrap().text().to_owned())
                .collect::<Vec<_>>(),
            expected_values
        );
        assert_eq!(
            values.iter().map(SyntaxNode::text).collect::<Vec<_>>(),
            expected_values
        );
    }
}

#[test]
fn a_scoped_type_key_and_a_unit_scoped_index_keep_their_node_kinds() {
    let parsed = ok(concat!(
        "package p; typedef int T; endpackage\n",
        "class C; localparam int I = 1; endclass\n",
        "module m; int a[2] = '{p::T: 10, $unit::C::I: 20}; endmodule",
    ));
    let pattern = ast::AssignPattern::cast(node(&parsed, ASSIGN_PATTERN)).unwrap();
    let keys: Vec<_> = pattern.items().map(|item| item.key().unwrap()).collect();
    assert_eq!(keys[0].kind(), DATA_TYPE);
    assert!(ast::is_expr(&keys[1]));
}

#[test]
fn explicit_assignment_pattern_types_are_distinct_from_casts() {
    for prefix in [
        "row_t",
        "pkg::row_t",
        "$unit::row_t",
        "C#(int)::row_t",
        "int",
        "type(x[0])",
    ] {
        let source = format!("module m; localparam P = {prefix} '{{default: 1}}; endmodule");
        let parsed = ok(&source);
        let typed = ast::TypedAssignPattern::from_syntax(node(&parsed, TYPED_ASSIGN_PATTERN));
        assert_eq!(typed.data_type().unwrap().text(), prefix);
        assert_eq!(typed.pattern().unwrap().items().count(), 1);
        assert!(parsed.syntax().descendant(CAST_EXPR).is_none());
    }
    let cast = ok("module m; localparam P = byte'(3); endmodule");
    assert!(cast.syntax().descendant(CAST_EXPR).is_some());
    assert!(cast.syntax().descendant(TYPED_ASSIGN_PATTERN).is_none());
    assert!(!parse("module m; localparam P = T'{1}; endmodule").is_ok());

    for invalid in ["4", "signed", "make()", "a[1]", "real"] {
        let source = format!("module m; localparam P = {invalid}'{{1}}; endmodule");
        assert!(!round_trip(&source).is_ok(), "{source}");
    }
}

#[test]
fn typed_assignment_pattern_suffixes_wrap_the_pattern() {
    let parsed = ok("module m; int q[$];
        localparam N = type(q)'{4, 5}.size();
        localparam L = byte'{default: 1'b1}[3:0];
        localparam H = pair_t'{1, 2}.hi[2:1];
        endmodule");
    let member = node(&parsed, MEMBER_EXPR);
    assert_eq!(member.text(), "type(q)'{4, 5}.size()");
    assert!(member.child_node(TYPED_ASSIGN_PATTERN).is_some());
    let mut selects = parsed
        .syntax()
        .descendants()
        .filter(|n| n.kind() == SELECT_EXPR);
    let low = selects.next().unwrap();
    assert_eq!(low.text(), "byte'{default: 1'b1}[3:0]");
    assert!(low.child_node(TYPED_ASSIGN_PATTERN).is_some());
    let high = selects.next().unwrap();
    assert_eq!(
        high.child_node(MEMBER_EXPR).unwrap().text(),
        "pair_t'{1, 2}.hi"
    );
}

/// The assignments whose target is an assignment pattern: the kind of the
/// assignment, the type before the apostrophe, the members in the order
/// written, and the right-hand side.
fn pattern_targets(
    parsed: &iapyx_syntax::Parse,
) -> Vec<(SyntaxKind, Option<String>, Vec<String>, String)> {
    parsed
        .syntax()
        .descendants()
        .filter(|node| {
            matches!(
                node.kind(),
                NET_ASSIGN | BLOCKING_ASSIGN | NONBLOCKING_ASSIGN
            )
        })
        .filter_map(|assign| {
            let lvalue = assign.child_node(LVALUE)?;
            // The whole target is one child of the left-hand side.
            let mut targets = lvalue.children();
            let target = targets.next()?;
            assert!(targets.next().is_none(), "{}", lvalue.text());
            let (ty, pattern) = match target.kind() {
                ASSIGN_PATTERN => (None, ast::AssignPattern::from_syntax(target)),
                TYPED_ASSIGN_PATTERN => {
                    let typed = ast::TypedAssignPattern::from_syntax(target);
                    (
                        Some(typed.data_type().unwrap().text().to_owned()),
                        typed.pattern().unwrap(),
                    )
                }
                _ => return None,
            };
            let members = pattern
                .items()
                .map(|item| item.value().unwrap().text().to_owned())
                .collect();
            let value = assign
                .children()
                .filter(|child| child.kind() != LVALUE)
                .last()
                .unwrap();
            Some((assign.kind(), ty, members, value.text().to_owned()))
        })
        .collect()
}

/// An assignment pattern, bare or after its type, is a `variable_lvalue`
/// and a `net_lvalue` (IEEE 1800-2017 Annex A.8.5 and A.6.7.1
/// `assignment_pattern_variable_lvalue` and `assignment_pattern_net_lvalue`,
/// §10.9): the target of a blocking, a nonblocking and a continuous
/// assignment is one node, with its members in the order written.
#[test]
fn an_assignment_pattern_is_the_target_of_an_assignment() {
    let parsed = ok(concat!(
        "module m;\n",
        "  typedef int a_t[2];\n",
        "  typedef logic [31:0] n_t [2];\n",
        "  int a, b;\n",
        "  int c[2] = '{3, 4};\n",
        "  wire [31:0] x, y;\n",
        "  wire [31:0] z[2];\n",
        "  assign n_t'{x, y} = z;\n",
        "  assign '{y, x} = z, '{x, y} = z;\n",
        "  initial begin\n",
        "    '{a, b} = c;\n",
        "    a_t'{b, a} = c;\n",
        "    '{a, b} <= c;\n",
        "    a_t'{b, a} <= #1 c;\n",
        "    a_t'{a, b} = '{3, 4};\n",
        "    lbl: '{a, c[0]} = c;\n",
        "  end\n",
        "  initial '{b, a} = c;\n",
        "  function automatic int f();\n",
        "    int p, q;\n",
        "    int r[2] = '{3, 4};\n",
        "    a_t'{p, q} = r;\n",
        "    '{q, p} = r;\n",
        "    return 10*p+q;\n",
        "  endfunction\n",
        "endmodule\n",
    ));
    let target = |kind, ty: Option<&str>, members: &[&str], value: &str| {
        (
            kind,
            ty.map(str::to_owned),
            members
                .iter()
                .map(|member| (*member).to_owned())
                .collect::<Vec<_>>(),
            value.to_owned(),
        )
    };
    assert_eq!(
        pattern_targets(&parsed),
        [
            target(NET_ASSIGN, Some("n_t"), &["x", "y"], "z"),
            target(NET_ASSIGN, None, &["y", "x"], "z"),
            target(NET_ASSIGN, None, &["x", "y"], "z"),
            target(BLOCKING_ASSIGN, None, &["a", "b"], "c"),
            target(BLOCKING_ASSIGN, Some("a_t"), &["b", "a"], "c"),
            target(NONBLOCKING_ASSIGN, None, &["a", "b"], "c"),
            target(NONBLOCKING_ASSIGN, Some("a_t"), &["b", "a"], "c"),
            target(BLOCKING_ASSIGN, Some("a_t"), &["a", "b"], "'{3, 4}"),
            target(BLOCKING_ASSIGN, None, &["a", "c[0]"], "c"),
            target(BLOCKING_ASSIGN, None, &["b", "a"], "c"),
            target(BLOCKING_ASSIGN, Some("a_t"), &["p", "q"], "r"),
            target(BLOCKING_ASSIGN, None, &["q", "p"], "r"),
        ]
    );
    // Neither the braces alone nor the type alone is read as something
    // else: no concatenation, and no task named as the type is.
    for kind in [CONCAT, TASK_ENABLE, CALL, ERROR] {
        assert!(parsed.syntax().descendant(kind).is_none(), "{kind:?}");
    }
}

/// Each type an assignment pattern expression takes (A.6.7.1
/// `assignment_pattern_expression_type`) opens a pattern target too, as the
/// first statement of a block, after another statement and in the clauses
/// of a `for` header. A pattern written as a member is a target of its own
/// (A.8.5).
#[test]
fn a_pattern_target_takes_each_type_and_stands_where_a_target_does() {
    for prefix in [
        "row_t",
        "pkg::row_t",
        "$unit::row_t",
        "C#(int)::row_t",
        "byte",
        "shortint",
        "int",
        "longint",
        "integer",
        "time",
        "type(c)",
    ] {
        // The first statement must get past declaration lookahead. Later
        // statements must keep their type through statement recovery.
        for (before, end) in [
            ("initial begin", "end"),
            ("initial begin a = 1;", "end"),
            ("initial fork a = 1;", "join"),
            ("task t(); a = 1;", "endtask"),
            ("function void f(); a = 1;", "endfunction"),
        ] {
            let source = format!("module m; {before} {prefix}'{{a, b}} = c; {end} endmodule");
            let parsed = ok(&source);
            let [(kind, ty, members, value)] = &pattern_targets(&parsed)[..] else {
                panic!("{source}");
            };
            assert_eq!(*kind, BLOCKING_ASSIGN, "{source}");
            assert_eq!(ty.as_deref(), Some(prefix), "{source}");
            assert_eq!(members, &["a", "b"], "{source}");
            assert_eq!(value, "c", "{source}");
            assert!(parsed.syntax().descendant(BLOCK_ITEM).is_none(), "{source}");
        }
        // The first clause of a `for` header stays an assignment: a type
        // there opens a declaration only before a name (A.6.8).
        let source = format!(
            "module m; initial for ({prefix}'{{a, b}} = c; a < 3; {prefix}'{{b, a}} = d) ; endmodule"
        );
        let parsed = ok(&source);
        let targets = pattern_targets(&parsed);
        let [(_, _, first, init), (_, _, second, step)] = &targets[..] else {
            panic!("{source}");
        };
        for (kind, ty, ..) in &targets {
            assert_eq!(*kind, BLOCKING_ASSIGN, "{source}");
            assert_eq!(ty.as_deref(), Some(prefix), "{source}");
        }
        assert_eq!(
            (first, init.as_str()),
            (&vec!["a".to_owned(), "b".to_owned()], "c")
        );
        assert_eq!(
            (second, step.as_str()),
            (&vec!["b".to_owned(), "a".to_owned()], "d")
        );
        assert!(parsed.syntax().descendant(VAR_DECL).is_none(), "{source}");

        // The same lookahead runs after a comma in an assignment list.
        let source =
            format!("module m; initial for (i = 0, {prefix}'{{a, b}} = c; i < 3; i++) ; endmodule");
        let parsed = ok(&source);
        assert_eq!(pattern_targets(&parsed), targets[..1], "{source}");
        assert!(parsed.syntax().descendant(VAR_DECL).is_none(), "{source}");
    }
    // A declaration in that clause is still one, a pattern as its value too.
    for declaration in ["int i = 0", "row_t r = '{1, 2}"] {
        let source = format!("module m; initial for ({declaration}; a < 3; a++) ; endmodule");
        let parsed = ok(&source);
        assert!(pattern_targets(&parsed).is_empty(), "{source}");
        assert!(parsed.syntax().descendant(VAR_DECL).is_some(), "{source}");
    }
    let parsed = ok(concat!(
        "module m;\n",
        "  initial begin\n",
        "    for ('{a, b} = c; a < 3; a_t'{a, b} = c, '{b, a} = c) ;\n",
        "    '{a, '{b, d}} = s;\n",
        "    force '{a, b} = c;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(pattern_targets(&parsed).len(), 4);
    let nested = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == ASSIGN_PATTERN)
        .map(|node| node.text().to_owned())
        .collect::<Vec<_>>();
    assert!(nested.contains(&"'{a, '{b, d}}".to_owned()), "{nested:?}");
    assert!(nested.contains(&"'{b, d}".to_owned()), "{nested:?}");
    let forced = node(&parsed, PROCD_ASSIGN);
    let forced = forced.child_node(LVALUE).unwrap();
    assert!(forced.child_node(ASSIGN_PATTERN).is_some());
}

/// The targets and the values the pattern target stands beside are read as
/// before: a braced list is a concatenation, a streaming concatenation is
/// one, a type before `'(` is a cast, and a pattern on the right is a value.
#[test]
fn a_pattern_target_leaves_concatenations_casts_and_pattern_values_alone() {
    let parsed = ok(concat!(
        "module m;\n",
        "  initial begin\n",
        "    {a, b} = 64'd5;\n",
        "    {>>{a, b}} = c;\n",
        "    d = int'(a);\n",
        "    c = '{a, b};\n",
        "    c = a_t'{a, b};\n",
        "    d = type(q)'{4, 5}.size();\n",
        "  end\n",
        "  assign {x, y} = z;\n",
        "endmodule\n",
    ));
    assert!(pattern_targets(&parsed).is_empty());
    let targets = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == LVALUE)
        .map(|lvalue| lvalue.children().next().unwrap().kind())
        .collect::<Vec<_>>();
    assert_eq!(
        targets,
        [
            CONCAT,
            STREAM_CONCAT,
            PATH_EXPR,
            PATH_EXPR,
            PATH_EXPR,
            PATH_EXPR,
            CONCAT
        ]
    );
    assert_eq!(node(&parsed, CAST_EXPR).text(), "int'(a)");
    let values = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == TYPED_ASSIGN_PATTERN)
        .count();
    assert_eq!(values, 2);
}

/// IEEE 1364-2005 has no assignment pattern, so none is a target there
/// (Annex A.8.5 of that standard). In IEEE 1800 a `defparam` and a genvar
/// name an identifier alone (A.4.1.3, A.4.2), a `new[...]` is the value of
/// a `nonrange_variable_lvalue` alone (A.6.2), which a pattern is not, and
/// a select or a member of a pattern is no target.
#[test]
fn a_pattern_target_is_refused_where_the_grammar_has_none() {
    for body in [
        "initial '{a, b} = c;",
        "initial a_t'{a, b} = c;",
        "initial '{a, b} <= c;",
        "initial a_t'{a, b} <= c;",
        "assign '{x, y} = z;",
        "assign n_t'{x, y} = z;",
    ] {
        let source = format!("module m; {body} endmodule");
        ok(&source);
        let verilog = parse(&source);
        assert!(!verilog.is_ok(), "{source}");
        assert_eq!(verilog.syntax().text(), source);
        assert!(
            verilog.syntax().descendant(ASSIGN_PATTERN).is_none(),
            "{source}"
        );
    }
    for (body, at, message) in [
        ("defparam '{a, b} = 1;", "'", "expected a name"),
        (
            "for (genvar i = 0; i < 2; '{i} = i + 1) begin end",
            "'",
            "expected a name",
        ),
        (
            "initial '{a, b} = new[3];",
            "new[3]",
            "whole right-hand side",
        ),
        (
            "initial a_t'{a, b} = new[3];",
            "new[3]",
            "whole right-hand side",
        ),
        // The pattern is the whole target (A.8.5): nothing selects from it.
        ("initial a_t'{a, b}[0] = c;", "[", "expected an assignment"),
        ("initial a_t'{a, b}.x = c;", ".", "expected an assignment"),
        ("initial '{a, b}[0] = c;", "[", "expected an assignment"),
    ] {
        let source = format!("module m; {body} endmodule");
        let parsed = round_trip(&source);
        let first = parsed
            .diagnostics()
            .first()
            .unwrap_or_else(|| panic!("{source}"));
        assert!(
            first.message.contains(message),
            "{source}: {}",
            first.message
        );
        assert_eq!(parsed.syntax().text_at(first.range), at, "{source}");
    }
}

/// An assignment pattern is a statement as the target of a write alone: it
/// is no subroutine call (IEEE 1800-2017 A.6.2, A.6.9). The statement after
/// it is read on its own.
#[test]
fn a_pattern_without_an_assignment_is_no_statement() {
    for pattern in [
        "'{a, b}",
        "pair_t'{a, b}",
        "int'{a, b}",
        "type(c)'{a, b}",
        "'{'{a, b}, c}",
    ] {
        let source = format!("module m; initial begin {pattern}; a = b; end endmodule");
        let parsed = round_trip(&source);
        let [error] = parsed.diagnostics() else {
            panic!("{source}: {:?}", parsed.diagnostics());
        };
        assert!(
            error.message.contains("expected an assignment"),
            "{source}: {}",
            error.message
        );
        assert_eq!(parsed.syntax().text_at(error.range), ";", "{source}");
        assert!(
            parsed.syntax().descendant(TASK_ENABLE).is_none(),
            "{source}"
        );
        assert!(
            parsed.syntax().descendant(BLOCKING_ASSIGN).is_some(),
            "{source}"
        );
    }
}

#[test]
fn assignment_patterns_use_one_key_form_in_every_context() {
    for (declaration, entry) in [
        ("localparam P = '{1, default: 0};", "default: 0"),
        ("localparam P = byte'{1, default: 0};", "default: 0"),
        ("localparam real P = '{default: 0, 1};", "1"),
        ("localparam int A[2] = '{0: '{1}, 2};", "2"),
        ("localparam int A[2] = '{int: '{1}, 2};", "2"),
        ("localparam int A[2] = '{0: 1, 2{3}};", "2{3}"),
        ("localparam int A[4] = '{2{1, 2}, default: 0};", "default: 0"),
        ("localparam int A[2][2] = '{'{1, 2}, '{default: 3, 4}};", "4"),
        ("typedef struct { int a; byte b; } s_t; localparam s_t S = '{1, byte: '{2}};", "byte: '{2}"),
        ("typedef struct { int a; byte b; } s_t; localparam s_t S = '{a: 1, default: 2, 3};", "3"),
        ("function automatic int f(); int a[string]; a = '{\"x\": 1, 2}; return 1; endfunction localparam P = f();", "2"),
        ("function automatic int f(); int a[2]; if (0) a = '{1, default: 0}; return 1; endfunction localparam P = f();", "default: 0"),
    ] {
        let source = format!("module m;\n{declaration}\nendmodule");
        let parsed = round_trip(&source);
        let [error] = parsed.diagnostics() else { panic!("{}", parsed.render("m.sv")) };
        assert_eq!(error.severity, iapyx_syntax::Severity::Error);
        assert_eq!(error.message, "an assignment pattern gives a key to every value or to none");
        assert_eq!(parsed.syntax().text_at(error.range), entry, "{source}");
    }
}

/// Every `,` of an assignment pattern has an entry after it (IEEE 1800-2017
/// Annex A.6.7.1). In each statement `@` stands for the trailing comma, and
/// the one diagnostic is at the `}` after it.
#[test]
fn a_trailing_comma_in_an_assignment_pattern_is_reported_at_the_closing_brace() {
    for statement in [
        "a = '{1, 2@};",
        "a = '{0: 1, 1: 2@};",
        "a = '{default: 0@};",
        "a = pair_t'{1, 2@};",
        "a = pair_t'{0: 1, 1: 2@};",
        "n = '{'{1, 2@}, 3};",
        "n = '{'{1, 2}, 3@};",
        "a = '{2{1, 2}@};",
        "a = '{2{'{1, 2@}}};",
        // The same reader takes a pattern that is a target (A.8.5).
        "'{b, c} = a; '{b, c@} = a;",
        "'{0: b, 1: c@} = a;",
        "pair_t'{b, c@} = a;",
        "pair_t'{0: b, 1: c@} <= a;",
    ] {
        let module = |comma: &str| {
            let statement = statement.replace('@', comma);
            format!(
                "module m;\ntypedef int pair_t[2];\npair_t a; int b, c;\n\
                 initial begin\n{statement}\nb = 7;\nend\nassign c = b;\nendmodule\n"
            )
        };
        for comma in [",", ", ", ",\n  ", ", /* } */ ", ", // }\n"] {
            let source = module(comma);
            let parsed = round_trip(&source);
            let [error] = parsed.diagnostics() else {
                panic!("{source}\n{}", parsed.render("m.sv"))
            };
            assert_eq!(error.severity, iapyx_syntax::Severity::Error);
            assert_eq!(
                error.message,
                "expected an assignment pattern entry after `,`, found `}`"
            );
            let before = module("@").find('@').unwrap();
            let brace = before + comma.len();
            assert_eq!(error.range.as_usize(), (brace, brace + 1), "{source}");
            // The statement and the item after the pattern are still read.
            for (kind, text) in [(BLOCKING_ASSIGN, "b = 7"), (NET_ASSIGN, "c = b")] {
                assert!(
                    parsed
                        .syntax()
                        .descendants()
                        .any(|node| node.kind() == kind && node.text().starts_with(text)),
                    "{source}"
                );
            }
        }
        let source = module("");
        let parsed = round_trip(&source);
        assert!(
            parsed.diagnostics().is_empty(),
            "{source}\n{}",
            parsed.render("m.sv")
        );
    }
}

/// The empty pattern and the matching patterns of §12.6, which the grammar
/// gives productions of their own, are read as before.
#[test]
fn the_trailing_comma_rule_leaves_empty_and_matching_patterns_alone() {
    for body in [
        "int q[$]; initial q = '{};",
        "initial case (a) matches '{.x, .y}: ; '{1, .*,}: ; endcase",
    ] {
        let parsed = round_trip(&format!("module m;\n{body}\nendmodule\n"));
        assert!(parsed.diagnostics().is_empty(), "{}", parsed.render("m.sv"));
    }
}

#[test]
fn a_dynamic_array_allocation_requires_a_variable_initializer_or_blocking_assignment() {
    for body in [
        "int d[] = (new[3]);",
        "localparam int D[] = new[3];",
        "initial d <= new[3];",
        "initial d += new[3];",
        "initial {d} = new[3];",
        "initial d = #1 new[3];",
        "typedef int dyn_t[]; initial for (dyn_t d = new[3]; 0;) ;",
        "initial d = (new[3]);",
        "initial d = new[new[3]];",
        "initial d = new[1](new[3]);",
        "initial take(new[3]);",
        "function automatic int f(); int x; if (0) x = 1 + new[3]; return 1; endfunction localparam P = f();",
    ] {
        let source = format!("module m;\n{body}\nendmodule");
        let parsed = round_trip(&source);
        let [error] = parsed.diagnostics() else { panic!("{}", parsed.render("m.sv")) };
        assert_eq!(error.severity, iapyx_syntax::Severity::Error);
        assert!(error.message.contains("whole right-hand side"), "{body}");
        assert_eq!(parsed.syntax().text_at(error.range), "new[3]", "{body}");
    }
}

#[test]
fn a_class_new_in_a_return_value_or_call_argument_is_a_syntax_error() {
    let invalid = concat!(
        "    if (1) return new;\n",
        "    if (1) return (new());\n",
        "    if (1) return new handle;\n",
        "    take(new, new());\n",
        "    take(.a((new)), .b(null));\n",
        "    take(f(new), new);\n",
        "    $display(new);\n",
    );
    let source = [
        "class C; endclass\nmodule top;\n  function C f(C handle);\n",
        invalid,
        "    handle = new;\n    return handle;\n  endfunction\nendmodule\n",
    ]
    .concat();
    let parsed = parse_systemverilog(&source);
    assert_eq!(parsed.syntax().text(), source);
    let errors: Vec<_> = parsed
        .diagnostics()
        .iter()
        .map(|diagnostic| {
            assert!(diagnostic.message.contains("a class `new` cannot appear"));
            let (start, end) = diagnostic.range.as_usize();
            assert_eq!(&source[start..end], "new");
            start
        })
        .collect();
    let first = source.find(invalid).unwrap();
    let expected: Vec<_> = invalid
        .match_indices("new")
        .map(|(offset, _)| first + offset)
        .collect();
    assert_eq!(errors, expected, "{}", parsed.render("test.sv"));
}

#[test]
fn nothing_follows_a_typed_constructor_call() {
    // Each suffix with the class `new` before it: a member, a method, a
    // select, a write, a statement call and a chain through `super`.
    for (body, what, at) in [
        ("x = C::new().a;", "member", "."),
        ("x = C::new(1).f();", "member", "."),
        ("x = C::new()[0];", "select", "["),
        ("x = pk::C#(8)::new().a.b;", "member", "."),
        ("C::new().a = 1;", "member", "."),
        ("C::new().f();", "member", "."),
        ("super.new().a = 1;", "member", "."),
    ] {
        let source = format!(
            "class D extends C;\n  function new();\n    {body}\n    x = 1;\n  endfunction\nendclass\n"
        );
        let parsed = parse_systemverilog(&source);
        assert_eq!(parsed.syntax().text(), source);
        let [error] = parsed.diagnostics() else {
            panic!("{body}: {}", parsed.render("m.sv"))
        };
        assert!(
            error
                .message
                .starts_with(&format!("a {what} cannot follow a class `new`")),
            "{body}: {}",
            error.message
        );
        assert_eq!(parsed.syntax().text_at(error.range), at, "{body}");
    }
    ok(concat!(
        "module m;\n",
        "  C c;\n",
        "  initial begin\n",
        "    c = C::new;\n",
        "    c = C::new();\n",
        "    c = pk::C#(8)::new(1);\n",
        "    x = c.make().a + C::make()[0];\n",
        "  end\n",
        "endmodule\n",
    ));
}

#[test]
fn expressions_of_ieee_1800() {
    let parsed = ok(concat!(
        "module m;\n",
        "  int a, b, c;\n",
        "  logic [63:0] d;\n",
        "  struct { int x; int y; } s;\n",
        "  byte pkt[];\n",
        "  int r;\n",
        "  initial begin\n",
        "    var type(a + b) v;\n",
        "    a = b inside { 1, [2:4], c };\n",
        "    a = c++ - --b;\n",
        "    if (s matches '{ .x: 1, .y }) a = 1;\n",
        "    s = '{ x: 1, y: 2 };\n",
        "    s = '{ default: 0, int: 1 };\n",
        "    s = '{ 3{1} };\n",
        "    d = {>> 8 {a, b ? c : a, b -> c}};\n",
        "    {<< byte {a, b}} = d;\n",
        "    a = int'(2.1 * 3.7);\n",
        "    a = 16'(b);\n",
        "    a = signed'(b);\n",
        "    a = pkg::t'(b);\n",
        "    a = my_t'(b);\n",
        "    a = (a + 1)'(b);\n",
        "    a = type(b)'(c);\n",
        "    if (type(a) == type(int)) a = $bits(logic [7:0]);\n",
        "    pkt = new[5](0);\n",
        "    r = q.sum with (item > 2);\n",
        "    r = f((* port *) s.x, (* mark *) .x(a), .y(b));\n",
        "    a = #1ns b;\n",
        "    a = (b = c) + 1;\n",
        "    a = {b, c}[1];\n",
        "    a = $;\n",
        "    pkt = {};\n",
        "    a = $root.top.m.r;\n",
        "    a = u.first();\n",
        "    a = e.name();\n",
        "    u = tagged valid (10);\n",
        "    a = b matches 1 ? 1 : 2;\n",
        "  end\n",
        "endmodule\n",
    ));
    let expr = |text: &str| -> SyntaxNode {
        ast::SourceFile::cast(parsed.syntax())
            .unwrap()
            .syntax()
            .descendants()
            .filter(|node| node.text() == text)
            .last()
            .unwrap_or_else(|| panic!("no node with the text {text:?}"))
    };
    let inside = ast::InsideExpr::cast(expr("b inside { 1, [2:4], c }")).unwrap();
    assert_eq!(inside.operand().unwrap().text(), "b");
    assert_eq!(inside.values().count(), 3);
    assert_eq!(
        ast::expr_kind(inside.syntax().clone()).map(|kind| matches!(kind, ExprKind::Inside(_))),
        Some(true)
    );
    let matches = ast::MatchesExpr::cast(expr("s matches '{ .x: 1, .y }")).unwrap();
    assert_eq!(matches.operand().unwrap().text(), "s");
    assert_eq!(matches.pattern().unwrap().text(), "'{ .x: 1, .y }");
    let pattern = ast::AssignPattern::cast(expr("'{ x: 1, y: 2 }")).unwrap();
    let elements: Vec<_> = pattern.items().collect();
    assert_eq!(elements.len(), 2);
    assert_eq!(elements[0].key_text(), Some("x"));
    assert_eq!(elements[0].value().unwrap().text(), "1");
    assert_eq!(elements[1].key_text(), Some("y"));
    let defaults = ast::AssignPattern::cast(expr("'{ default: 0, int: 1 }")).unwrap();
    let elements: Vec<_> = defaults.items().collect();
    assert!(elements[0].is_default() && elements[0].key().is_none());
    assert_eq!(elements[0].value().unwrap().text(), "0");
    assert_eq!(elements[1].key_text(), None);
    assert_eq!(elements[1].value().unwrap().text(), "1");
    assert_eq!(expr("'{ 3{1} }").kind(), ASSIGN_PATTERN);
    assert_eq!(expr("3{1}").kind(), REPLICATION);
    let stream = ast::StreamConcat::cast(expr("{>> 8 {a, b ? c : a, b -> c}}")).unwrap();
    assert_eq!(stream.operator(), Some(">>"));
    assert_eq!(stream.slice_size().unwrap().text(), "8");
    assert_eq!(
        stream
            .expressions()
            .map(|node| node.text().to_owned())
            .collect::<Vec<_>>(),
        ["a", "b ? c : a", "b -> c"]
    );
    let bytes = ast::StreamConcat::cast(expr("{<< byte {a, b}}")).unwrap();
    assert_eq!(bytes.slice_size().unwrap().text(), "byte");
    assert_eq!(bytes.syntax().text_range().len(), "{<< byte {a, b}}".len());
    let cast = ast::CastExpr::cast(expr("int'(2.1 * 3.7)")).unwrap();
    assert_eq!(cast.type_text(), Some("int"));
    assert_eq!(cast.expression().unwrap().text(), "(2.1 * 3.7)");
    assert_eq!(
        ast::CastExpr::cast(expr("16'(b)")).unwrap().type_text(),
        Some("16")
    );
    assert_eq!(
        ast::CastExpr::cast(expr("signed'(b)")).unwrap().type_text(),
        Some("signed")
    );
    assert_eq!(
        ast::CastExpr::cast(expr("pkg::t'(b)")).unwrap().type_text(),
        Some("pkg::t")
    );
    assert_eq!(
        ast::CastExpr::cast(expr("type(b)'(c)"))
            .unwrap()
            .type_text(),
        Some("type(b)")
    );
    // A size in parentheses is one expression before the apostrophe; the
    // operand is the parenthesized expression after it (IEEE 1800-2017 A.8.5).
    let sized = ast::CastExpr::cast(expr("(a + 1)'(b)")).unwrap();
    assert_eq!(sized.type_text(), Some("(a + 1)"));
    assert_eq!(sized.expression().unwrap().text(), "(b)");
    let type_expression = ast::TypeExpr::cast(expr("type(a + b)")).unwrap();
    assert_eq!(type_expression.operand().unwrap().text(), "a + b");
    let declared = ast::VarDecl::cast(expr("var type(a + b) v;")).unwrap();
    assert!(declared.is_var());
    assert!(declared.data_type().unwrap().type_expression().is_some());
    assert_eq!(
        ast::TypeExpr::cast(expr("type(int)"))
            .unwrap()
            .operand()
            .unwrap()
            .kind(),
        DATA_TYPE
    );
    let bits = ast::Call::cast(expr("$bits(logic [7:0])")).unwrap();
    assert_eq!(bits.args().unwrap().exprs().count(), 0);
    assert_eq!(bits.syntax().text(), "$bits(logic [7:0])");
    let new = ast::NewExpr::cast(expr("new[5](0)")).unwrap();
    assert_eq!(new.size().unwrap().text(), "[5]");
    assert_eq!(new.args().unwrap().exprs().count(), 1);
    let call = ast::Call::cast(expr("q.sum with (item > 2)")).unwrap();
    assert_eq!(call.callee().unwrap().text(), "q.sum");
    assert_eq!(call.syntax().text(), "q.sum with (item > 2)");
    assert_eq!(node(&parsed, WITH_CLAUSE).text(), "with (item > 2)");
    let named = ast::Call::cast(expr("f((* port *) s.x, (* mark *) .x(a), .y(b))")).unwrap();
    let arguments: Vec<_> = named.args().unwrap().args().collect();
    assert_eq!(
        arguments.iter().map(|arg| arg.name()).collect::<Vec<_>>(),
        [None, Some("x"), Some("y")]
    );
    assert_eq!(arguments[1].expr().unwrap().text(), "(a)");
    let literal = ast::Number::cast(expr("1ns")).unwrap();
    assert!(literal.is_time_literal());
    assert_eq!(literal.time_unit(), Some("ns"));
    assert_eq!(expr("#1ns").kind(), DELAY_CONTROL);
    assert_eq!(expr("(b = c)").kind(), PAREN_EXPR);
    assert_eq!(expr("b = c").kind(), BLOCKING_ASSIGN);
    assert_eq!(expr("{b, c}[1]").kind(), CONCAT);
    assert_eq!(expr("[1]").kind(), SELECT);
    assert!(parsed
        .syntax()
        .descendant_tokens()
        .any(|token| token.kind() == DOLLAR));
    assert_eq!(expr("{}").kind(), CONCAT);
    assert_eq!(expr("$root.top.m.r").kind(), PATH_EXPR);
    assert_eq!(expr("u.first()").kind(), CALL);
    assert_eq!(expr("e.name()").kind(), CALL);
    let tagged = ast::TaggedExpr::cast(expr("tagged valid (10)")).unwrap();
    assert_eq!(tagged.member().unwrap().name(), Some("valid"));
    // The parentheses are the payload's own (§11.9).
    assert_eq!(tagged.value().unwrap().text(), "(10)");
    assert_eq!(expr("b matches 1").kind(), MATCHES_EXPR);
    let postfix = ast::PostfixExpr::cast(expr("c++")).unwrap();
    assert_eq!(postfix.operator(), Some("++"));
    assert_eq!(postfix.operand().unwrap().text(), "c");
    let prefix = ast::UnaryExpr::cast(expr("--b")).unwrap();
    assert_eq!(prefix.op(), Some("--"));
}

#[test]
fn functions_and_tasks_with_the_new_port_forms() {
    let parsed = ok(concat!(
        "module m;\n",
        "  function automatic int f(input int a, output logic [7:0] b = 0, ref int c, const ref int d, inout e);\n",
        "    int i;\n",
        "    typedef int local_t;\n",
        "    import mypkg::*;\n",
        "    if (a == 0) return 1;\n",
        "    return a + 1;\n",
        "  endfunction : f\n",
        "  function void g();\n",
        "    return;\n",
        "  endfunction\n",
        "  task static t(int N);\n",
        "    input y;\n",
        "    return;\n",
        "  endtask\n",
        "endmodule\n",
    ));
    let functions: Vec<ast::FunctionDecl> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == FUNCTION_DECL)
        .filter_map(ast::FunctionDecl::cast)
        .collect();
    let f = &functions[0];
    assert!(f.is_automatic());
    assert_eq!(f.return_type(), Some("int"));
    assert_eq!(f.name(), Some("f"));
    let ports: Vec<_> = f.ports().collect();
    assert_eq!(ports.len(), 5);
    assert_eq!(
        ports
            .iter()
            .map(|port| port.direction())
            .collect::<Vec<_>>(),
        [
            Some("input"),
            Some("output"),
            Some("ref"),
            Some("ref"),
            Some("inout")
        ]
    );
    assert!(ports[3].is_const() && !ports[2].is_const());
    assert_eq!(
        ports[1]
            .default_value()
            .map(|value| value.text().to_string()),
        Some("0".to_string())
    );
    assert_eq!(ports[1].name(), Some("b"));
    assert_eq!(f.items().count(), 3);
    assert_eq!(f.statements().count(), 2);
    assert_eq!(f.syntax().text_range().len(), f.text().len());
    assert!(f.text().ends_with("endfunction : f"));
    let statements: Vec<Stmt> = f.statements().collect();
    assert!(matches!(statements[1].kind(), StmtKind::Return(_)));
    let returns = ast::ReturnStmt::cast(node(&parsed, RETURN_STMT)).unwrap();
    assert_eq!(returns.value().unwrap().text(), "1");
    assert_eq!(functions[1].return_type(), Some("void"));
    assert_eq!(functions[1].ports().count(), 0);
    let task = ast::TaskDecl::cast(node(&parsed, TASK_DECL)).unwrap();
    assert!(!task.is_automatic());
    // The body declares `y` beside the list of the header, which is an item
    // of the body and no port of the task (A.2.7).
    let ports: Vec<_> = task.ports().collect();
    assert_eq!(ports.len(), 1);
    assert_eq!(ports[0].name(), Some("N"));
    let items: Vec<_> = task.items().collect();
    assert_eq!(items.len(), 1);
    let declared = ast::TfPort::cast(items[0].child_node(TF_PORT).unwrap()).unwrap();
    assert_eq!(declared.name(), Some("y"));
    assert_eq!(declared.direction(), Some("input"));
}

#[test]
fn generate_constructs_need_no_generate_keyword() {
    let parsed = ok(concat!(
        "module m #(parameter P = 1, N = 2) (output logic [7:0] q);\n",
        "  genvar i, j;\n",
        "  if (P) begin : then\n",
        "    wire w;\n",
        "  end else begin : otherwise\n",
        "    wire w;\n",
        "  end\n",
        "  for (genvar i = 0; i < N; i++) begin : loop\n",
        "    wire [7:0] w;\n",
        "  end\n",
        "  case (P)\n",
        "    1: wire w;\n",
        "    default: reg r;\n",
        "  endcase\n",
        "  generate\n",
        "    for (j = 0; j < N; j = j + 1) wire w;\n",
        "  endgenerate\n",
        "  assign q = '0;\n",
        "endmodule\n",
    ));
    let items: Vec<Item> = items(&parsed);
    assert_eq!(
        items.iter().map(Item::kind).collect::<Vec<_>>(),
        [
            GENVAR_DECL,
            GENERATE_IF,
            GENERATE_FOR,
            GENERATE_CASE,
            GENERATE_REGION,
            CONT_ASSIGN
        ]
    );
    let r#gen = match &items[1] {
        Item::GenerateConstruct(node) => ast::GenerateIf::cast(node.clone()).unwrap(),
        _ => panic!("a conditional generate construct is an item of the module body"),
    };
    assert_eq!(
        r#gen.then_item().unwrap().syntax().text(),
        "begin : then\n    wire w;\n  end"
    );
    assert!(r#gen.else_item().is_some());
    let r#for = ast::GenerateFor::cast(node(&parsed, GENERATE_FOR)).unwrap();
    assert_eq!(r#for.spec().unwrap().text(), "genvar i = 0; i < N; i++");
    let block = ast::GenerateBlock::cast(r#for.body().unwrap()).unwrap();
    assert_eq!(block.name(), Some("loop"));
    assert_eq!(r#for.spec().unwrap().last_token().unwrap().text(), "++");
    assert_eq!(items[5].kind(), CONT_ASSIGN);
}

#[test]
fn a_loop_generate_header_takes_one_assignment_in_each_clause() {
    for (source, clause, init, step) in [
        (
            concat!(
                "module m;\n",
                "  genvar i, j;\n",
                "  for (i = 0,@j = 0; i < 2; i++) wire w;\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the initialization",
            "i = 0",
            "i++",
        ),
        (
            concat!(
                "module m;\n",
                "  for (genvar i = 0,@j = 0; i < 2; i++) wire w;\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the initialization",
            "genvar i = 0",
            "i++",
        ),
        (
            concat!(
                "module m;\n",
                "  genvar j;\n",
                "  for (genvar i = 0,@j = (0; i < 2; i++) wire w;\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the initialization",
            "genvar i = 0",
            "i++",
        ),
        (
            concat!(
                "module m;\n",
                "  genvar j;\n",
                "  for (genvar i = 0; i < 2; i++,@j++) wire w;\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the step",
            "genvar i = 0",
            "i++",
        ),
        (
            concat!(
                "module m;\n",
                "  genvar j;\n",
                "  for (genvar i = 0; i < 2; i++,@j = (1)) wire w;\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the step",
            "genvar i = 0",
            "i++",
        ),
        (
            concat!(
                "module m;\n",
                "  genvar j;\n",
                "  for (genvar i = 0; i < 2; i++,@j = f((i + 1), 2)) wire w;\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the step",
            "genvar i = 0",
            "i++",
        ),
        (
            concat!(
                "module m;\n",
                "  for (genvar i = 0; i < 2; i = i + 1,@i = i + 1) wire w;\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the step",
            "genvar i = 0",
            "i = i + 1",
        ),
        (
            concat!(
                "module m;\n",
                "  genvar i, j;\n",
                "  generate\n",
                "    for (i = 0,@j = 0; i < 2; i = i + 1) wire w;\n",
                "  endgenerate\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the initialization",
            "i = 0",
            "i = i + 1",
        ),
        (
            concat!(
                "module m;\n",
                "  genvar i, j;\n",
                "  generate\n",
                "    for (i = 0; i < 2; i = i + 1,@j = j + 1) wire w;\n",
                "  endgenerate\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the step",
            "i = 0",
            "i = i + 1",
        ),
        (
            concat!(
                "module m;\n",
                "  genvar i, j;\n",
                "  generate\n",
                "    for (i = 0; i < 2; i = i + 1,@j = (j + 1)) wire w;\n",
                "  endgenerate\n",
                "  wire v;\n",
                "endmodule\n"
            ),
            "the step",
            "i = 0",
            "i = i + 1",
        ),
    ] {
        let language = if source.contains("generate") {
            Language::Verilog2005
        } else {
            Language::SystemVerilog
        };
        let at = source.find('@').unwrap();
        let line = source[..at].matches('\n').count() + 1;
        let column = at - source[..at].rfind('\n').map_or(0, |newline| newline + 1);
        let program = source.replace('@', "");
        let parsed = language.parse(&program);
        assert_eq!(
            parsed.render("test.sv"),
            format!(
                "test.sv:{line}:{column}: error: {clause} of a loop generate construct takes one \
                 assignment, found `,`\n"
            ),
            "{program}"
        );
        assert_eq!(
            parsed.syntax().text(),
            program,
            "the tree does not round-trip"
        );
        let r#for = ast::GenerateFor::cast(node(&parsed, GENERATE_FOR)).unwrap();
        let spec = r#for.spec().unwrap();
        let read: Vec<_> = spec
            .children()
            .filter(|part| part.kind() != ERROR)
            .collect();
        let skipped: Vec<_> = spec
            .children()
            .filter(|part| part.kind() == ERROR)
            .collect();
        let [skipped] = skipped.as_slice() else {
            panic!("one skipped list in {program}")
        };
        assert_eq!(
            read.iter().map(SyntaxNode::text).collect::<Vec<_>>(),
            [init, "i < 2", step],
            "{program}"
        );
        assert_eq!(read[0].kind(), BLOCKING_ASSIGN, "{program}");
        assert_eq!(read[2].kind(), BLOCKING_ASSIGN, "{program}");
        assert!(skipped.text().starts_with(','), "{program}");
        assert_eq!(r#for.body().unwrap().text(), "wire w;", "{program}");
        assert_eq!(items(&parsed).last().unwrap().kind(), NET_DECL, "{program}");
    }
    for (source, language) in [
        (
            "module m;\n  for (genvar i = 0; i < 2; i++) wire w;\nendmodule\n",
            Language::SystemVerilog,
        ),
        (
            "module m;\n  initial for (int i = 0, j = 0; i < 2; i++, j++) ;\nendmodule\n",
            Language::SystemVerilog,
        ),
        (
            "module m;\n  initial for (i = 0, j = 0; i < 2; i = i + 1, j = j + 1) ;\nendmodule\n",
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module m;\n",
                "  integer i, j;\n",
                "  initial for (i = 0, j = 0; i < 2; i = i + 1, j = j + 1) ;\n",
                "endmodule\n"
            ),
            Language::Verilog2005,
        ),
        (
            concat!(
                "module m;\n",
                "  genvar i;\n",
                "  generate for (i = 0; i < 2; i = i + 1) wire w; endgenerate\n",
                "endmodule\n"
            ),
            Language::Verilog2005,
        ),
    ] {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{source}\n{}", parsed.render("test.sv"));
    }
}

#[test]
fn what_is_not_read_yet_is_reported_by_name_and_the_rest_is_parsed() {
    // A keyword that opens a statement of the verification half in an
    // expression is reported by name.
    let expression = parse_systemverilog("module m; initial x = cover; endmodule");
    assert!(expression.render("test.sv").contains(
        "`cover` is a SystemVerilog construct this parser does not read in an expression"
    ));
    // A keyword that opens a declaration is not an operand either.
    let operand = parse_systemverilog("module m; initial x = checker; endmodule");
    assert!(!operand.is_ok());
    ok("module m; initial r = y.randomize() with { x > 0; }; endmodule");
    // What the verification half adds to a body is read, each construct
    // into a node of its own kind.
    let read = ok(concat!(
        "module m;\n",
        "  class c;\n",
        "    int x;\n",
        "  endclass\n",
        "  int y;\n",
        "  sequence s;\n",
        "    @(posedge clk) a ##1 b;\n",
        "  endsequence\n",
        "  checker c;\n",
        "    int x;\n",
        "  endchecker\n",
        "  initial begin\n",
        "    assert (y == 0) else $error(\"bad\");\n",
        "    y = 1;\n",
        "  end\n",
        "endmodule\n",
        "program p;\n",
        "endprogram\n",
        "module n; int z; endmodule\n",
    ));
    let of_kind = |kind: SyntaxKind| -> Vec<SyntaxNode> {
        read.syntax()
            .descendants()
            .filter(|node| node.kind() == kind)
            .collect()
    };
    assert_eq!(
        of_kind(CLASS_DECL)
            .iter()
            .map(|node| node.text())
            .collect::<Vec<_>>(),
        ["class c;\n    int x;\n  endclass"]
    );
    assert_eq!(of_kind(SEQUENCE_DECL).len(), 1);
    assert_eq!(of_kind(IMMEDIATE_ASSERTION).len(), 1);
    assert_eq!(of_kind(PROGRAM_DECL).len(), 1);
    assert_eq!(
        of_kind(CHECKER_DECL)
            .iter()
            .map(|node| node.text())
            .collect::<Vec<_>>(),
        ["checker c;\n    int x;\n  endchecker"]
    );
    assert_eq!(
        of_kind(CHECKER_ITEM)
            .iter()
            .map(|node| node.text())
            .collect::<Vec<_>>(),
        ["int x;"]
    );
    let descriptions = ast::SourceFile::cast(read.syntax())
        .unwrap()
        .descriptions()
        .count();
    assert_eq!(descriptions, 3);
    assert_eq!(read.syntax().text(), read.source());
    assert_eq!(
        ast::SourceFile::cast(read.syntax())
            .unwrap()
            .all_errors()
            .count(),
        0
    );
}

#[test]
fn nettype_bind_let_and_the_compilation_unit() {
    let parsed = ok(concat!(
        "timeunit 1ns / 1ps;\n",
        "parameter int TOP = 4;\n",
        "typedef logic [7:0] byte_t;\n",
        "import p::x;\n",
        "module m;\n",
        "  nettype real real_net with (input real driver[]);\n",
        "  nettype byte_t b_net;\n",
        "  let op(x, y) = x | y;\n",
        "  bind top: u1 sub #(.W(2)) u2 (.a(a));\n",
        "endmodule\n",
    ));
    let descriptions = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .descriptions()
        .count();
    assert_eq!(descriptions, 1);
    let top_items: Vec<_> = parsed
        .syntax()
        .child_nodes(MODULE_ITEM)
        .map(Item::from_node)
        .collect();
    assert_eq!(
        top_items.iter().map(Item::kind).collect::<Vec<_>>(),
        [TIMEUNIT_DECL, PARAM_DECL, TYPEDEF_DECL, IMPORT_DECL]
    );
    let timeunit = ast::TimeunitDecl::cast(node(&parsed, TIMEUNIT_DECL)).unwrap();
    assert_eq!(timeunit.unit(), Some("1ns"));
    assert_eq!(timeunit.precision(), Some("1ps"));
    let items: Vec<Item> = items(&parsed);
    assert_eq!(
        items.iter().map(Item::kind).collect::<Vec<_>>(),
        [NETTYPE_DECL, NETTYPE_DECL, LET_DECL, BIND_DECL]
    );
    assert_eq!(
        items[0].syntax().text(),
        "nettype real real_net with (input real driver[]);"
    );
    assert_eq!(items[1].syntax().text(), "nettype byte_t b_net;");
    assert_eq!(
        items[3].syntax().text(),
        "bind top: u1 sub #(.W(2)) u2 (.a(a));"
    );
}

/// A formal of a `let` writes a data type or `untyped`, and no direction
/// (IEEE 1800 §11.12, A.2.11 `let_port_item`). One that writes neither, or
/// `untyped`, is untyped; a formal of a task or a function takes no
/// `untyped` (A.2.3).
#[test]
fn let_ports_take_a_type_or_untyped_and_no_direction() {
    let parsed = ok(concat!(
        "module m;\n",
        "  typedef logic [7:0] byte_t;\n",
        "  let f(a, untyped b, byte_t c [2], untyped d [2] = 8'h00) = a;\n",
        "endmodule\n",
    ));
    let ports: Vec<ast::TfPort> = node(&parsed, LET_DECL)
        .descendants()
        .filter(|node| node.kind() == TF_PORT)
        .filter_map(ast::TfPort::cast)
        .collect();
    assert_eq!(
        ports
            .iter()
            .map(|port| port.syntax().text().to_string())
            .collect::<Vec<_>>(),
        ["a", "untyped b", "byte_t c [2]", "untyped d [2] = 8'h00"]
    );
    assert_eq!(
        ports.iter().map(|port| port.name()).collect::<Vec<_>>(),
        [Some("a"), Some("b"), Some("c"), Some("d")]
    );
    assert_eq!(
        ports
            .iter()
            .map(|port| port.inherits_type())
            .collect::<Vec<_>>(),
        [true, false, false, false]
    );
    assert_eq!(
        ports
            .iter()
            .map(|port| port.is_untyped())
            .collect::<Vec<_>>(),
        [false, true, false, true]
    );
    assert_eq!(
        ports
            .iter()
            .map(|port| port.writes_type())
            .collect::<Vec<_>>(),
        [false, false, true, false]
    );
    assert_eq!(
        ports
            .iter()
            .map(|port| port.direction())
            .collect::<Vec<_>>(),
        [None, None, None, None]
    );
    for header in [
        "function f(untyped a); endfunction",
        "task t(untyped a); endtask",
        "function f(input a, untyped b); endfunction",
    ] {
        assert!(!parse_systemverilog(header).is_ok(), "{header}");
    }
    // A direction before the name of a formal of a `let` is reported once.
    let parsed = round_trip("module m; let f(input a, b) = a; endmodule\n");
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:1:17: error: a formal argument of a `let` has no direction\n"
    );
    let ports: Vec<ast::TfPort> = node(&parsed, LET_DECL)
        .descendants()
        .filter(|node| node.kind() == TF_PORT)
        .filter_map(ast::TfPort::cast)
        .collect();
    assert_eq!(
        ports.iter().map(|port| port.name()).collect::<Vec<_>>(),
        [Some("a"), Some("b")]
    );
    // So are `var` and `const ref`, and what follows the `let` is still read.
    let direction = "a formal argument of a `let` has no direction";
    let var = "a formal argument of a `let` is not declared with `var`";
    for (formals, column, message) in [
        ("var a", 17, var),
        ("var int a", 17, var),
        ("(* keep *) var a", 28, var),
        ("a, var b", 20, var),
        ("const ref a", 17, direction),
        ("const ref int a", 17, direction),
        ("(* keep *) const ref a", 28, direction),
        ("ref var a", 17, direction),
        ("input var int a", 17, direction),
    ] {
        let parsed = round_trip(&format!(
            "module m; let f({formals}) = a; logic w; assign w = 1'b0; endmodule\n"
        ));
        assert_eq!(
            parsed.render("test.sv"),
            format!("test.sv:1:{column}: error: {message}\n"),
            "{formals}"
        );
        assert_eq!(
            items(&parsed).iter().map(Item::kind).collect::<Vec<_>>(),
            [LET_DECL, VAR_DECL, CONT_ASSIGN],
            "{formals}"
        );
    }
}

#[test]
fn recovery_in_systemverilog_reports_once_with_line_and_column() {
    let parsed = parse_systemverilog(
        "module m;\n  logic [7:0] ;\n  int y;\n  always_ff q <= ;\n  int z;\nendmodule\n",
    );
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:2:15: error: expected a name\ntest.sv:4:18: error: expected an expression, found `;`\n"
    );
    assert_eq!(
        items(&parsed).iter().map(Item::kind).collect::<Vec<_>>(),
        [VAR_DECL, VAR_DECL, ALWAYS, VAR_DECL]
    );
    // A construct that ends the file early is reported, not followed.
    let truncated = parse_systemverilog("module m;\n  struct { int a;\n  int b;\n");
    assert_eq!(truncated.diagnostics().len(), 1);
    let truncated = parse_systemverilog("module m;\n  if (a) begin\n");
    assert_eq!(truncated.diagnostics().len(), 1);
}

#[test]
fn an_unread_item_is_reported_once() {
    // A forward typedef of an interface class is read (§6.18, §8.27), in
    // a module and in a package alike, as one forward declaration.
    for source in [
        "module m;\n  typedef interface class ic;\nendmodule\n",
        "package p;\n  typedef interface class ic;\nendpackage\n",
    ] {
        let parsed = ok(source);
        let typedef = ast::TypedefDecl::cast(node(&parsed, TYPEDEF_DECL)).unwrap();
        assert!(typedef.is_forward());
        assert_eq!(typedef.name(), Some("ic"));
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
fn a_list_element_that_reads_nothing_is_reported_once_with_or_without_white_space() {
    // Each pair differs only in the white space before the offending
    // token, which the element's node emits before it reads anything.
    let cases: [(&str, &str, &str, &str); 9] = [
        (
            "interface i;\n  modport m ( 5 );\nendinterface\n",
            "interface i;\n  modport m (5 );\nendinterface\n",
            "5",
            "expected a name",
        ),
        (
            "module m;\n  initial case (x)\n    endtask\n  endcase\nendmodule\n",
            "module m;\n  initial case (x)endtask\n  endcase\nendmodule\n",
            "endtask",
            "expected a case item, found `endtask`",
        ),
        // An interface is an item of a module (§A.1.4), so this one is
        // read, and reported for its missing closer where the module ends.
        (
            "module m;\n  interface x;\nendmodule\n",
            "module m;interface x;\nendmodule\n",
            "endmodule",
            "expected `endinterface`, found `endmodule`",
        ),
        // The keyword of a description no body holds, without a name.
        (
            "module m;\n  primitive ;\nendmodule\n",
            "module m;primitive;\nendmodule\n",
            "primitive",
            "expected a module item, found `primitive`",
        ),
        (
            "package p;\n  interface x;\nendpackage\n",
            "package p;interface x;\nendpackage\n",
            "interface",
            "expected `endpackage`, found `interface`",
        ),
        (
            "module m;\n  function f;\n    x = 1;\n    endtask\n  endfunction\nendmodule\n",
            "module m;\n  function f;\n    x = 1;endtask\n  endfunction\nendmodule\n",
            "endtask",
            "expected a statement, found `endtask`",
        ),
        (
            "module m;\n  task t;\n    x = 1;\n    endfunction\n  endtask\nendmodule\n",
            "module m;\n  task t;\n    x = 1;endfunction\n  endtask\nendmodule\n",
            "endfunction",
            "expected a statement, found `endfunction`",
        ),
        (
            "module m;\n  initial begin\n    x = 1;\n    endtask\n  end\nendmodule\n",
            "module m;\n  initial begin\n    x = 1;endtask\n  end\nendmodule\n",
            "endtask",
            "expected a statement, found `endtask`",
        ),
        (
            "module m;\n  generate\n    wire w;\n    interface\n  endgenerate\nendmodule\n",
            "module m;\n  generate\n    wire w;interface\n  endgenerate\nendmodule\n",
            "interface",
            "expected a module item, found `interface`",
        ),
    ];
    for (spaced, tight, offending, message) in cases {
        for source in [spaced, tight] {
            let parsed = parse_systemverilog(source);
            let rendered = parsed.render("test.sv");
            let named: Vec<_> = parsed
                .diagnostics()
                .iter()
                .filter(|diagnostic| diagnostic.message == message)
                .collect();
            assert_eq!(named.len(), 1, "{source}\n{rendered}");
            let span = parsed.line_index().span(source, named[0].range.start);
            assert_eq!(
                (span.line, span.column),
                position(source, offending),
                "{source}\n{rendered}"
            );
            assert_eq!(
                parsed.syntax().text(),
                source,
                "the tree does not round-trip"
            );
        }
    }
}

#[test]
fn a_stray_token_after_a_statement_is_reported_once_and_the_statements_around_it_are_whole() {
    // A token that cannot start a statement and that no statement reads,
    // after a good statement: it is reported once, at the token, in every
    // loop that reads statements, and the statements and the closer around
    // it are whole. Each pair differs only in the white space before the
    // offending token.
    let cases: [(&str, &str, &str, SyntaxKind, SyntaxKind); 5] = [
        (
            "module m;\n  always_comb begin\n    x = 1;\n    +\n    y = 2;\n  end\nendmodule\n",
            "module m;\n  always_comb begin\n    x = 1;+\n    y = 2;\n  end\nendmodule\n",
            "+",
            SEQ_BLOCK,
            KW_end,
        ),
        (
            "module m;\n  initial fork\n    x = 1;\n    )\n    y = 2;\n  join_none\nendmodule\n",
            "module m;\n  initial fork\n    x = 1;)\n    y = 2;\n  join_none\nendmodule\n",
            ")",
            PAR_BLOCK,
            KW_join_none,
        ),
        (
            "module m;\n  function automatic void f();\n    begin\n      x = 1;\n      +\n      y = 2;\n    end\n  endfunction\nendmodule\n",
            "module m;\n  function automatic void f();\n    begin\n      x = 1;+\n      y = 2;\n    end\n  endfunction\nendmodule\n",
            "+",
            SEQ_BLOCK,
            KW_end,
        ),
        (
            "module m;\n  function automatic int f;\n    x = 1;\n    )\n    y = 2;\n  endfunction\nendmodule\n",
            "module m;\n  function automatic int f;\n    x = 1;)\n    y = 2;\n  endfunction\nendmodule\n",
            ")",
            FUNCTION_DECL,
            KW_endfunction,
        ),
        (
            "module m;\n  task automatic t;\n    begin\n      x = 1;\n      )\n      y = 2;\n    end\n  endtask\nendmodule\n",
            "module m;\n  task automatic t;\n    begin\n      x = 1;)\n      y = 2;\n    end\n  endtask\nendmodule\n",
            ")",
            SEQ_BLOCK,
            KW_end,
        ),
    ];
    for (spaced, tight, stray, construct, closer) in cases {
        for source in [spaced, tight] {
            let parsed = parse_systemverilog(source);
            let rendered = parsed.render("test.sv");
            let diagnostics = parsed.diagnostics();
            assert_eq!(diagnostics.len(), 1, "{source}\n{rendered}");
            assert_eq!(
                diagnostics[0].message,
                format!("expected a statement, found `{stray}`"),
                "{source}"
            );
            let span = parsed.line_index().span(source, diagnostics[0].range.start);
            assert_eq!(
                (span.line, span.column),
                position(source, stray),
                "{source}\n{rendered}"
            );
            let root = parsed.syntax();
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
            assert_eq!(root.text(), source, "the tree does not round-trip");
        }
    }
}

#[test]
fn a_token_no_item_reads_is_reported_once_after_a_good_item_of_every_body_of_ieee_1800() {
    // Each pair differs only in the white space before the offending
    // token, which the recovery's error node emits before it skips.
    let cases: [(&str, &str, SyntaxKind, SyntaxKind); 3] = [
        (
            "module m;\n  logic a;\n  +\nendmodule\n",
            "module m;\n  logic a;+\nendmodule\n",
            MODULE_DECL,
            KW_endmodule,
        ),
        (
            "interface i;\n  logic a;\n  +\nendinterface\n",
            "interface i;\n  logic a;+\nendinterface\n",
            INTERFACE_DECL,
            KW_endinterface,
        ),
        (
            "package p;\n  int a;\n  +\nendpackage\n",
            "package p;\n  int a;+\nendpackage\n",
            PACKAGE_DECL,
            KW_endpackage,
        ),
    ];
    for (spaced, tight, body, closer) in cases {
        for source in [spaced, tight] {
            let parsed = parse_systemverilog(source);
            let rendered = parsed.render("test.sv");
            let (line, column) = position(source, "+");
            assert_eq!(
                rendered,
                format!("test.sv:{line}:{column}: error: expected a module item, found `+`\n"),
                "{source}"
            );
            assert_eq!(
                parsed.syntax().text(),
                source,
                "the tree does not round-trip"
            );
            // The item before the token and the closer after it are whole,
            // and the token is kept in an error node between them.
            let body = node(&parsed, body);
            let items: Vec<_> = body.child_nodes(MODULE_ITEM).map(Item::from_node).collect();
            assert_eq!(
                items.iter().map(Item::kind).collect::<Vec<_>>(),
                [VAR_DECL],
                "{source}"
            );
            let error = body.child_node(ERROR).unwrap();
            assert_eq!(error.text(), "+", "{source}");
            assert!(
                body.children_with_tokens()
                    .any(|element| element.kind() == closer),
                "{source}"
            );
        }
    }
    // An item of the compilation-unit scope (§3.8.1) is read the same
    // way, and the item after the token is a separate item still.
    for source in ["int a;\n  +\nint b;\n", "int a;+\nint b;\n"] {
        let parsed = parse_systemverilog(source);
        let (line, column) = position(source, "+");
        assert_eq!(
            parsed.render("test.sv"),
            format!("test.sv:{line}:{column}: error: expected a module item, found `+`\n"),
            "{source}"
        );
        assert_eq!(
            parsed.syntax().text(),
            source,
            "the tree does not round-trip"
        );
        let items: Vec<Item> = parsed
            .syntax()
            .child_nodes(MODULE_ITEM)
            .map(Item::from_node)
            .collect();
        assert_eq!(
            items.iter().map(Item::kind).collect::<Vec<_>>(),
            [VAR_DECL, VAR_DECL],
            "{source}"
        );
        assert_eq!(
            items
                .iter()
                .map(|item| item.syntax().text())
                .collect::<Vec<_>>(),
            ["int a;", "int b;"],
            "{source}"
        );
        let error = parsed.syntax().child_node(ERROR).unwrap();
        assert_eq!(error.text(), "+", "{source}");
    }
}

#[test]
fn an_empty_list_element_is_skipped_without_ending_the_list() {
    for (source, column) in [
        ("interface i;\n  modport m ( , x);\nendinterface\n", 15),
        ("interface i;\n  modport m (, x);\nendinterface\n", 14),
    ] {
        let parsed = parse_systemverilog(source);
        assert_eq!(
            parsed.render("test.sv"),
            format!("test.sv:2:{column}: error: expected a name\n"),
            "{source}"
        );
        let modports: Vec<_> = node(&parsed, INTERFACE_DECL)
            .descendants()
            .filter_map(ast::ModportItem::cast)
            .collect();
        assert_eq!(modports.len(), 1, "{source}");
        let ports: Vec<_> = modports[0].ports().collect();
        assert_eq!(
            ports.iter().map(|port| port.text()).collect::<Vec<_>>(),
            ["", "x"],
            "{source}"
        );
        assert_eq!(parsed.syntax().text(), source);
    }
    for (source, column, control) in [
        (
            "module m;\n  initial @(a, , b) x = 1;\nendmodule\n",
            16,
            "@(a, , b)",
        ),
        (
            "module m;\n  initial @(a,, b) x = 1;\nendmodule\n",
            15,
            "@(a,, b)",
        ),
    ] {
        let parsed = parse_systemverilog(source);
        assert_eq!(
            parsed.render("test.sv"),
            format!("test.sv:2:{column}: error: expected an expression, found `,`\n"),
            "{source}"
        );
        let Item::Process(process) = items(&parsed).pop().unwrap() else {
            panic!("an initial process, {source}")
        };
        assert_eq!(
            process.child_node(EVENT_CONTROL).unwrap().text(),
            control,
            "{source}"
        );
        let statement = ast::Initial::cast(process).unwrap().statement().unwrap();
        let StmtKind::Blocking(assign) = statement.kind() else {
            panic!("a blocking assignment, {source}")
        };
        assert_eq!(assign.lvalue().unwrap().text(), "x", "{source}");
        assert_eq!(parsed.syntax().text(), source);
    }
}

#[test]
fn deeply_nested_patterns_and_streams_are_reported_not_a_crash() {
    let n = 50_000;
    let deep = |open: &str, close: &str| {
        format!(
            "module m; int a; initial a = {}a{}; endmodule\nmodule n; endmodule\n",
            open.repeat(n),
            close.repeat(n)
        )
    };
    for (open, close) in [("'{", "}"), ("{>> {", "}"), ("{", "}")] {
        assert_nesting_reported(parse_systemverilog, deep(open, close));
    }
}

#[test]
fn the_tree_round_trips_a_file_that_uses_every_added_construct() {
    let source = "`timescale 1ns/1ps\ninterface bus #(parameter W = 8) (input logic clk);\n  logic [W-1:0] data;\n  modport m (input clk, output data);\nendinterface : bus\npackage p;\n  typedef enum { A, B } e_t;\n  function automatic int f(int x); return x + 1; endfunction\nendpackage : p\nmodule top import p::*; (input logic clk, output logic [7:0] q);\n  timeunit 1ns;\n  struct packed { logic [3:0] lo, hi; } s;\n  e_t state;\n  typedef union tagged { void Empty; int Word; } u_t;\n  u_t u;\n  event done, ack;\n  int mem[0:3], dyn[], q[$];\n  wire logic [7:0] w = '{default: '0};\n  always_ff @(posedge clk iff en) q <= #1ns mem[0] + 8'(s);\n  initial begin : blk\n    int i;\n    for (int j = 0; j < 4; j++) mem[j] = j;\n    do begin i++; end while (i < 3);\n    foreach (mem[k]) $display(\"%d\", mem[k]);\n    if (i inside {1, [2:3]}) q = {<< 8 {w}};\n    else void'(p::f(i));\n    i = const'(3);\n    u = tagged Word i;\n    if (u matches tagged Word .v &&& (v > 0)) i = 1;\n    wait_order(done, ack) i = 1; else i = 0;\n  end : blk\n  final $finish;\nendmodule : top\n";
    let parsed = ok(source);
    assert_eq!(parsed.syntax().text(), source);
    let tokens: Vec<String> = parsed
        .syntax()
        .descendant_tokens()
        .map(|token| token.text().to_string())
        .collect();
    assert_eq!(tokens.concat(), source);
    assert_eq!(
        ast::SourceFile::cast(parsed.syntax())
            .unwrap()
            .descriptions()
            .count(),
        3
    );
}

#[test]
fn a_parameter_port_led_by_its_data_type() {
    // §A.1.3 `parameter_port_declaration ::= data_type list_of_param_assignments`.
    for source in [
        "module b #(int N = 4) (input logic c); endmodule\n",
        "module d #(parameter int N = 4, int M = 5) (input logic c); endmodule\n",
        "module f #(parameter int N = 4, logic [3:0] M = 4'h2) (input logic c); endmodule\n",
    ] {
        ok(source);
    }
    let parsed =
        ok("module f #(parameter int N = 4, logic [3:0] M = 4'h2) (input logic c); endmodule\n");
    assert_eq!(
        parsed
            .syntax()
            .descendants()
            .filter(|n| n.kind() == PARAM_ASSIGN)
            .count(),
        2
    );
}

#[test]
fn a_modport_method_prototype_with_its_return_type() {
    // §25.5.4 `modport_tf_port ::= method_prototype | tf_identifier`.
    let parsed = ok(concat!(
        "interface i (input logic clk);\n",
        "  modport mp (input clk, import function void f(input int a), export function int g(input int b), import task t(), import u);\n",
        "endinterface\n",
    ));
    let modport = ast::ModportItem::cast(node(&parsed, MODPORT_ITEM)).unwrap();
    let ports: Vec<_> = modport.ports().collect();
    assert_eq!(ports.len(), 5);
    assert_eq!(ports[0].direction(), Some("input"));
    assert_eq!(ports[1].direction(), None);
    assert!(ports[1].is_import());
    assert_eq!(ports[2].direction(), None);
    assert!(ports[2].is_export());
}

#[test]
fn a_modport_port_names_a_clocking_block() {
    // §A.2.9 `modport_clocking_declaration ::= clocking clocking_identifier`.
    let parsed = ok(concat!(
        "interface bus;\n",
        "  logic clk;\n",
        "  modport m (clocking cb, input logic a, output b, clocking other_cb);\n",
        "endinterface\n",
    ));
    let modport = ast::ModportItem::cast(node(&parsed, MODPORT_ITEM)).unwrap();
    let ports: Vec<_> = modport.ports().collect();
    assert_eq!(ports.len(), 4);
    assert!(ports[0].is_clocking());
    assert_eq!(ports[0].text(), "clocking cb");
    assert_eq!(ports[0].name(), Some("cb"));
    assert_eq!(ports[0].direction(), None);
    assert!(ports[0].names().is_empty());
    assert!(!ports[0].is_import() && !ports[0].is_export());
    assert_eq!(ports[1].direction(), Some("input"));
    assert!(!ports[1].is_clocking());
    assert_eq!(ports[2].direction(), Some("output"));
    assert!(!ports[2].is_clocking());
    assert!(ports[3].is_clocking());
    assert_eq!(ports[3].name(), Some("other_cb"));
    // The block itself is read as well, as a clocking declaration the
    // modport names.
    let parsed = ok(concat!(
        "interface bus;\n",
        "  logic c;\n",
        "  clocking cb @(posedge c);\n",
        "  endclocking\n",
        "  modport m (clocking cb);\n",
        "endinterface\n",
    ));
    let clocking = ast::ClockingDecl::from_syntax(node(&parsed, CLOCKING_DECL));
    assert_eq!(clocking.name(), Some("cb"));
    let port = ast::ModportPort::cast(node(&parsed, MODPORT_PORT)).unwrap();
    assert!(port.is_clocking());
    assert_eq!(port.name(), Some("cb"));
}

#[test]
fn unpacked_dimensions_use_the_outer_index_tokens() {
    let parsed = ok(concat!(
        "module m;\n",
        "  localparam N = 3;\n",
        "  logic fixed_size[2*N], any_index[ * ], pending[$:2*N], typed_index[logic [2*N:0]], by_record[struct packed { int x; }];\n",
        "endmodule\n",
    ));
    let declaration = ast::VarDecl::cast(node(&parsed, VAR_DECL)).unwrap();
    let names = declaration.names();
    let dims: Vec<_> = names
        .iter()
        .map(|item| item.dimensions().next().unwrap())
        .collect();
    assert_eq!(dims[0].size().unwrap().text(), "2*N");
    assert!(!dims[0].is_wildcard() && !dims[0].is_associative());
    assert!(dims[1].is_wildcard() && dims[1].is_associative());
    assert!(dims[2].is_queue() && !dims[2].is_associative());
    assert_eq!(dims[2].queue_bound().unwrap().text(), "2*N");
    assert!(dims[3].is_associative() && !dims[3].is_wildcard());
    assert!(dims[4].is_associative() && dims[4].size().is_none());
}

#[test]
fn increment_accessors_read_the_outer_operator() {
    let parsed = ok(concat!(
        "module m;\n",
        "  int a[4], i, value;\n",
        "  initial begin\n",
        "    a[i++]--;\n",
        "    value = a[i++]--;\n",
        "  end\n",
        "endmodule\n",
    ));
    let stmt = ast::IncDecStmt::cast(node(&parsed, INC_DEC_STMT)).unwrap();
    assert_eq!(stmt.operator(), Some("--"));
    assert!(!stmt.is_prefix());
    let assignment = node(&parsed, BLOCKING_ASSIGN);
    let postfix = ast::PostfixExpr::cast(assignment.descendant(POSTFIX_EXPR).unwrap()).unwrap();
    assert_eq!(postfix.operator(), Some("--"));
    assert_eq!(postfix.operand().unwrap().text(), "a[i++]");
}

#[test]
fn subroutine_accessors_read_the_declaration_header() {
    let parsed = ok(concat!(
        "module m;\n",
        "  function implicit_result(input int i);\n",
        "    implicit_result = i[0];\n",
        "  endfunction\n",
        "  function static void f();\n",
        "    automatic int i;\n",
        "  endfunction\n",
        "  task static t();\n",
        "    automatic int i;\n",
        "  endtask\n",
        "endmodule\n",
    ));
    let functions: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::FunctionDecl::cast)
        .collect();
    assert_eq!(functions[0].return_type(), None);
    assert_eq!(functions[1].return_type(), Some("void"));
    assert!(!functions[1].is_automatic());
    let task = ast::TaskDecl::cast(node(&parsed, TASK_DECL)).unwrap();
    assert!(!task.is_automatic());
}

#[test]
fn case_accessors_read_the_outer_case_qualifier() {
    let parsed = ok(concat!(
        "module m;\n",
        "  int p, v;\n",
        "  initial case (p)\n",
        "    0: if (p inside {1, 2}) v = 0;\n",
        "    1: case (v) matches 2: v = 3; endcase\n",
        "    2: case (v) inside [1:2]: v = 4; endcase\n",
        "  endcase\n",
        "endmodule\n",
    ));
    let kinds: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::CaseStmt::cast)
        .map(|case| (case.is_inside(), case.is_matches()))
        .collect();
    assert_eq!(kinds, [(false, false), (false, true), (true, false)]);
}

#[test]
fn aggregate_accessors_read_their_own_modifiers() {
    let parsed = ok(concat!(
        "typedef struct { struct packed signed { logic x; } inner; } outer_s;\n",
        "typedef union { union tagged packed signed { logic x; } inner; } outer_u;\n",
        "typedef struct packed unsigned { logic x; } unsigned_s;\n",
        "typedef union packed unsigned { logic x; } unsigned_u;\n",
    ));
    let structs: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::StructDecl::cast)
        .map(|decl| (decl.is_packed(), decl.is_signed()))
        .collect();
    assert_eq!(structs, [(false, false), (true, true), (true, false)]);
    let unions: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::UnionDecl::cast)
        .map(|decl| (decl.is_packed(), decl.is_tagged(), decl.is_signed()))
        .collect();
    assert_eq!(
        unions,
        [
            (false, false, false),
            (true, true, true),
            (true, false, false)
        ]
    );
}

#[test]
fn declaration_signing_distinguishes_signed_unsigned_and_omitted() {
    for (signing, expected) in [("signed", true), ("unsigned", false), ("", false)] {
        let parsed = ok(&format!(
            "module m (input logic {signing} a);\n\
             parameter logic {signing} p = 0;\n\
             wire logic {signing} w;\n\
             logic {signing} v;\n\
             endmodule\n"
        ));
        let port = ast::PortDecl::cast(node(&parsed, PORT_DECL)).unwrap();
        assert_eq!(port.is_signed(), expected, "port with {signing:?}");
        let param = ast::ParamDecl::cast(node(&parsed, PARAM_DECL)).unwrap();
        assert_eq!(param.is_signed(), expected, "parameter with {signing:?}");
        let net = ast::NetDecl::cast(node(&parsed, NET_DECL)).unwrap();
        assert_eq!(net.is_signed(), expected, "net with {signing:?}");
        let variable = ast::VarDecl::cast(node(&parsed, VAR_DECL)).unwrap();
        assert_eq!(variable.is_signed(), expected, "variable with {signing:?}");
    }
}

#[test]
fn the_logical_implication_and_equivalence_operators() {
    // §11.4.7, Table 11-5: `->` and `<->` are the lowest-precedence binary
    // operators and group to the right.
    assert_eq!(sv_kinds("a <-> b"), vec![IDENT, EQUIV, IDENT]);
    // The Verilog-2005 reading has no such operator.
    assert_eq!(
        kinds("a<->b", Language::Verilog2005),
        vec![IDENT, LT, ARROW, IDENT]
    );
    let parsed = ok(concat!(
        "module top();\n",
        "  wire a, b, c, d;\n",
        "  assign c = a <-> b;\n",
        "  assign d = a -> b;\n",
        "  assign d = a -> b -> c;\n",
        "  assign d = (a -> b) <-> c;\n",
        "  assign d = a && b -> c || d;\n",
        "  assign d = a ? b : c -> d;\n",
        "  event ev;\n",
        "  initial begin\n",
        "    a = b -> c -> d;\n",
        "    -> ev;\n",
        "    #5 -> ev;\n",
        "    if (a -> b) -> ev;\n",
        "  end\n",
        "endmodule\n",
    ));
    assert_eq!(
        parsed
            .syntax()
            .descendants()
            .filter(|n| n.kind() == EVENT_TRIGGER)
            .count(),
        3
    );
    // Implication binds looser than `?:` and than `&&` / `||`.
    let parsed = ok("module m; wire a, b, c, d; assign d = a ? b : c -> d; endmodule\n");
    let tree = dump(&parsed.syntax());
    let binary = tree.find("BINARY_EXPR").expect("a binary expression");
    let conditional = tree.find("CONDITIONAL_EXPR").expect("a conditional");
    assert!(
        binary < conditional,
        "`->` must enclose the conditional:\n{tree}"
    );
    // Chains nest to the right: `a -> (b -> c)`.
    let parsed = ok("module m; wire a, b, c, d; assign d = a -> b -> c; endmodule\n");
    let outer = node(&parsed, BINARY_EXPR);
    let inner: Vec<_> = outer
        .descendants()
        .filter(|n| n.kind() == BINARY_EXPR)
        .collect();
    assert_eq!(inner.len(), 1);
    assert_eq!(inner[0].text(), "b -> c");
    // Malformed input terminates with a diagnostic, not a hang.
    assert!(!parse_systemverilog("module m; wire a; assign a = b <->; endmodule\n").is_ok());
}

#[test]
fn a_nettype_declaration_at_the_compilation_unit() {
    ok("nettype real rn;\nmodule top; endmodule\n");
}

#[test]
fn a_pattern_binds_a_name_or_a_wildcard_under_tagged_and_in_a_case_arm() {
    ok(concat!(
        "module top;\n",
        "  initial begin\n",
        "    case (tu) matches\n",
        "      tagged Valid .v : i = v;\n",
        "      tagged Valid 5 : i = 0;\n",
        "      tagged Valid .* : i = 1;\n",
        "      .v : i = 1;\n",
        "      tagged Invalid &&& (i > 0) : i = 0;\n",
        "      default: ;\n",
        "    endcase\n",
        "    if (tu matches tagged Valid .v) i = v;\n",
        "    if (tu matches tagged Valid 5) i = 0;\n",
        "    if (tu matches tagged Valid .*) i = 0;\n",
        "    if (tu matches .*) i = 0;\n",
        "    if (tu matches tagged Invalid) i = 0;\n",
        "  end\n",
        "endmodule\n",
    ));
}

#[test]
fn a_matching_case_item_has_one_pattern_followed_by_its_own_optional_guard() {
    let parsed = parse_systemverilog(
        "module m; int x; initial case (x) matches 1 ? 2 : 3 | 4 &&& x ? 1 : 0: ; endcase endmodule",
    );
    assert!(parsed.is_ok(), "{}", parsed.render("case.sv"));
    let item = ast::CaseItem::cast(node(&parsed, CASE_ITEM)).unwrap();
    assert_eq!(item.patterns().next().unwrap().text(), "1 ? 2 : 3 | 4");
    assert_eq!(item.guard().unwrap().text(), "x ? 1 : 0");
    ok("module m; initial case (0) 0, 1: ; endcase endmodule");
    assert!(
        !parse_systemverilog("module m; initial case (0) matches 0, 1: ; endcase endmodule")
            .is_ok()
    );
}

#[test]
fn tag_and_pattern_identifiers_are_unqualified() {
    for qualifier in ["", "$unit::", "pkg::"] {
        for item in [
            format!("u w = tagged {qualifier}n 1;"),
            format!("initial if (v matches tagged {qualifier}n .x) ;"),
            format!("initial if (v matches .{qualifier}x) ;"),
            format!("initial if (v matches '{{ .{qualifier}n: .x }}) ;"),
        ] {
            let source =
                format!("module m; typedef union tagged {{ int n; }} u; u v; {item} endmodule");
            assert_eq!(
                parse_systemverilog(&source).is_ok(),
                qualifier.is_empty(),
                "{item}"
            );
        }
    }
}

// ---- the verification half of IEEE 1800 --------------------------------------

/// The statements of the `initial` block of a module, in order.
fn initial_statements(parsed: &iapyx_syntax::Parse) -> Vec<Stmt> {
    ast::Initial::cast(node(parsed, INITIAL))
        .unwrap()
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == SEQ_BLOCK)
        .find_map(ast::SeqBlock::cast)
        .expect("a block in the initial")
        .statements()
        .collect()
}

#[test]
fn program_blocks_are_read_like_modules() {
    // §A.1.4 `program_declaration`: the shape of a module, `endprogram`
    // closing it.
    let parsed = ok(concat!(
        "program automatic prog(input wire a, output int b);\n",
        "  int c;\n",
        "  initial b = a + c;\n",
        "endprogram : prog\n",
        "module top();\n",
        "  wire a;\n",
        "  int b;\n",
        "  prog p(.a(a), .b(b));\n",
        "endmodule\n",
    ));
    let descriptions: Vec<Description> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .descriptions()
        .collect();
    assert_eq!(descriptions.len(), 2);
    let Description::Program(program) = &descriptions[0] else {
        panic!("the first description is not a program: {descriptions:?}");
    };
    assert_eq!(program.name(), Some("prog"));
    assert_eq!(program.header().unwrap().lifetime(), Some("automatic"));
    assert_eq!(program.end_label(), Some("prog"));
    let kinds: Vec<SyntaxKind> = program.items().map(|item| item.kind()).collect();
    assert_eq!(kinds, [VAR_DECL, INITIAL]);
    assert_eq!(descriptions[1].name(), Some("top"));
}

#[test]
fn classes_and_their_members() {
    // §A.1.2 `class_declaration` and `class_item`, §8.
    let parsed = ok(concat!(
        "typedef class C2;\n",
        "typedef interface class C3;\n",
        "virtual class Base #(int W = 8, type T = logic);\n",
        "  static int id;\n",
        "  protected rand int value;\n",
        "  local const bit [W-1:0] mask = '0;\n",
        "  C2 next;\n",
        "  pure virtual function void print();\n",
        "  virtual task run(int n = 1);\n",
        "    id++;\n",
        "  endtask\n",
        "  extern function new(int v);\n",
        "  static constraint limits { value dist { [0:W] :/ 9, W+1 := 1 }; }\n",
        "endclass : Base\n",
        "interface class Sink #(type D = int);\n",
        "  pure virtual function void put(D d);\n",
        "endclass\n",
        "class Derived extends Base #(4) implements Sink #(int), pkg::Other;\n",
        "  function void print();\n",
        "    $display(\"%d\", value);\n",
        "  endfunction\n",
        "endclass\n",
        "module m;\n",
        "  Derived#(9) d;\n",
        "  virtual interface bus v;\n",
        "  virtual Base v;\n",
        "  virtual bus.slave b;\n",
        "  initial begin\n",
        "    d = new(3);\n",
        "    d = new d;\n",
        "    d.value = this.x;\n",
        "    v = d;\n",
        "    if (v == null) $error(\"none\");\n",
        "  end\n",
        "endmodule\n",
    ));
    let classes: Vec<ast::ClassDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == CLASS_DECL)
        .map(ast::ClassDecl::from_syntax)
        .collect();
    assert_eq!(
        classes.iter().map(|class| class.name()).collect::<Vec<_>>(),
        [Some("Base"), Some("Sink"), Some("Derived")]
    );
    let [base, sink, derived] = classes.as_slice() else {
        unreachable!()
    };
    assert!(base.is_virtual() && !base.is_interface());
    assert_eq!(base.end_label(), Some("Base"));
    assert_eq!(base.parameters().unwrap().assignments().count(), 2);
    assert!(base.extends().next().is_none());
    let members: Vec<ast::ClassItemKind> = base.items().map(|item| item.kind()).collect();
    assert_eq!(members.len(), 8);
    let ast::ClassItemKind::Property(id) = &members[0] else {
        panic!("the first item is not a property: {members:?}");
    };
    assert_eq!(id.names()[0].name(), Some("id"));
    let ast::ClassItemKind::Method(print) = &members[4] else {
        panic!("the fifth item is not a method: {members:?}");
    };
    assert!(print.is_pure() && print.is_virtual() && print.is_prototype());
    let ast::ClassItemKind::Method(run) = &members[5] else {
        panic!("the sixth item is not a method: {members:?}");
    };
    assert!(run.is_virtual() && !run.is_prototype());
    assert!(matches!(run.body(), Some(ast::MethodBody::Task(_))));
    let ast::ClassItemKind::Method(new) = &members[6] else {
        panic!("the seventh item is not a method: {members:?}");
    };
    assert!(new.is_extern() && new.is_prototype());
    assert_eq!(new.body().unwrap().name(), Some("new"));
    let ast::ClassItemKind::Constraint(limits) = &members[7] else {
        panic!("the eighth item is not a constraint: {members:?}");
    };
    assert!(limits.is_static());
    assert!(sink.is_interface());
    assert_eq!(
        derived
            .extends()
            .map(|class| class.name().unwrap().to_string())
            .collect::<Vec<_>>(),
        ["Base"]
    );
    assert_eq!(
        derived
            .extends()
            .flat_map(|class| class.parameters())
            .map(|values| values.text().to_string())
            .collect::<Vec<_>>(),
        ["#(4)"]
    );
    assert_eq!(
        derived
            .implements()
            .map(|class| class.path().unwrap().text().to_string())
            .collect::<Vec<_>>(),
        ["Sink", "pkg::Other"]
    );
    let derived_items: Vec<ast::ClassItem> = derived.items().collect();
    assert!(matches!(
        derived_items[0].kind(),
        ast::ClassItemKind::Method(_)
    ));
    // A forward declaration of a class is a forward `typedef` (§8.27).
    let forwards: Vec<ast::TypedefDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == TYPEDEF_DECL)
        .map(ast::TypedefDecl::from_syntax)
        .collect();
    assert_eq!(forwards.len(), 2);
    assert!(forwards.iter().all(|typedef| typedef.is_forward()));
    assert_eq!(
        forwards
            .iter()
            .map(|typedef| typedef.name())
            .collect::<Vec<_>>(),
        [Some("C2"), Some("C3")]
    );
    // Class types in declarations, and the handles used in statements.
    let items: Vec<Item> = items(&parsed);
    let [derived_var, _, base_var, bus_var, _] = items.as_slice() else {
        panic!("the module's items: {items:?}");
    };
    let Item::Var(derived_var) = derived_var else {
        panic!("not a variable: {items:?}");
    };
    let class_type = derived_var.data_type().unwrap().class_type().unwrap();
    assert!(!class_type.is_virtual());
    assert_eq!(class_type.name(), Some("Derived"));
    assert_eq!(class_type.parameters().unwrap().text(), "#(9)");
    assert_eq!(
        derived_var.data_type().unwrap().type_name().unwrap().text(),
        "Derived"
    );
    let Item::Var(base_var) = base_var else {
        panic!("not a variable: {items:?}");
    };
    let virtual_class = base_var.data_type().unwrap().class_type().unwrap();
    assert!(virtual_class.is_virtual() && !virtual_class.is_interface());
    let Item::Var(bus_var) = bus_var else {
        panic!("not a variable: {items:?}");
    };
    let virtual_bus = bus_var.data_type().unwrap().class_type().unwrap();
    assert!(virtual_bus.is_virtual() && !virtual_bus.is_interface());
    assert_eq!(virtual_bus.path().unwrap().text(), "bus");
    assert_eq!(virtual_bus.modport(), Some("slave"));
    let Item::Var(virtual_if) = &items[1] else {
        panic!("not a variable: {items:?}");
    };
    let interface_type = virtual_if.data_type().unwrap().class_type().unwrap();
    assert!(interface_type.is_interface());
    assert_eq!(interface_type.path().unwrap().text(), "bus");
    let statements = initial_statements(&parsed);
    assert_eq!(statements.len(), 5);
    let StmtKind::Blocking(assign) = statements[0].kind() else {
        panic!("{:?}", statements[0].kind());
    };
    let new = match expr_of_kind(assign.syntax()) {
        Some(ExprKind::New(new)) => new,
        _ => panic!("no `new` in {}", assign.syntax().text()),
    };
    assert_eq!(new.args().unwrap().exprs().count(), 1);
    assert!(new.copied().is_none());
    let StmtKind::Blocking(copy) = statements[1].kind() else {
        panic!("{:?}", statements[1].kind());
    };
    let copy = match expr_of_kind(copy.syntax()) {
        Some(ExprKind::New(new)) => new,
        _ => panic!("no `new` in {}", copy.syntax().text()),
    };
    assert_eq!(copy.copied().unwrap().text(), "d");
    let StmtKind::Blocking(this) = statements[2].kind() else {
        panic!("{:?}", statements[2].kind());
    };
    assert!(this.syntax().text().contains("this.x"));
    let StmtKind::If(condition) = statements[4].kind() else {
        panic!("{:?}", statements[4].kind());
    };
    assert!(condition.syntax().text().contains("v == null"));
}

/// The first expression of a kind among a node's descendants.
fn expr_of_kind(node: &SyntaxNode) -> Option<ExprKind> {
    node.clone()
        .descendants()
        .filter_map(ast::expr_kind)
        .find(|kind| matches!(kind, ExprKind::New(_)))
}

#[test]
fn methods_are_declared_outside_their_class_and_prototyped_inside_it() {
    // §8.24 and §A.2.3 `function_prototype`: the name is scoped, and a
    // prototype ends at its header.
    let parsed = ok(concat!(
        "class C;\n",
        "  extern function void f(int a, output int b);\n",
        "  extern local static task t();\n",
        "  function new;\n",
        "  endfunction : new\n",
        "endclass\n",
        "function void C::f(int a, output int b);\n",
        "  b = a;\n",
        "endfunction\n",
        "task C::t();\n",
        "  $display(\"t\");\n",
        "endtask\n",
    ));
    let methods: Vec<ast::ClassMethod> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == CLASS_METHOD)
        .map(ast::ClassMethod::from_syntax)
        .collect();
    assert_eq!(methods.len(), 3);
    assert_eq!(methods[0].body().unwrap().name(), Some("f"));
    assert!(methods[0].is_prototype());
    assert_eq!(methods[1].visibility(), Some("local"));
    assert!(methods[1].is_static());
    assert!(!methods[2].is_prototype());
    assert_eq!(methods[2].body().unwrap().name(), Some("new"));
    let outside: Vec<ast::FunctionDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == FUNCTION_DECL)
        .map(ast::FunctionDecl::from_syntax)
        .filter(|function| function.syntax().text().contains("::"))
        .collect();
    assert_eq!(outside.len(), 1);
    assert_eq!(
        outside[0].syntax().text(),
        "function void C::f(int a, output int b);\n  b = a;\nendfunction"
    );
}

/// The segments of a scoped name, as the typed view lists them.
fn scoped_path(segments: &[&str]) -> Vec<String> {
    segments.iter().map(|segment| segment.to_string()).collect()
}

/// `$unit ::` is a `package_scope` (§A.1.9, §3.12.1), so a type is named
/// through it wherever one is named through a package (§A.2.1.1
/// `ps_type_identifier`). The scope is the first segment of the type's
/// path, the system identifier it is in an expression.
#[test]
fn unit_scope_qualifies_a_type() {
    let parsed = ok(concat!(
        "typedef int T;\n",
        "class C; endclass\n",
        "module top($unit::T p, input $unit::T q);\n",
        "  $unit::T x = 1;\n",
        "  wire $unit::T w;\n",
        "  var $unit::T v;\n",
        "  input $unit::T r;\n",
        "  parameter $unit::T P = 3;\n",
        "  typedef $unit::T U;\n",
        "  $unit::T [3:0] a;\n",
        "  $unit::C #(T) h;\n",
        "  struct packed { $unit::T m; } s;\n",
        "  function $unit::T f($unit::T b);\n",
        "    $unit::T l = b;\n",
        "    return l;\n",
        "  endfunction\n",
        "  initial $display(x, $unit::T'(3));\n",
        "endmodule\n",
        "$unit::T y;\n",
    ));
    let mut data_types = Vec::new();
    let mut scoped = Vec::new();
    for data_type in parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == DATA_TYPE)
    {
        data_types.push(data_type.text().to_owned());
        if data_type.first_token_text() == Some("$unit") {
            let path = ast::DataType::cast(data_type).unwrap().type_name().unwrap();
            scoped.push((path.segments().collect::<Vec<_>>(), path.is_system()));
        }
    }
    assert_eq!(
        data_types,
        [
            "$unit::T",                      // p
            "$unit::T",                      // q
            "$unit::T",                      // x
            "$unit::T",                      // w
            "$unit::T",                      // v
            "$unit::T",                      // r
            "$unit::T",                      // P
            "$unit::T",                      // U
            "$unit::T [3:0]",                // a
            "$unit::C #(T)",                 // h
            "struct packed { $unit::T m; }", // s
            "$unit::T",                      // m
            "$unit::T",                      // the return type of f
            "$unit::T",                      // b
            "$unit::T",                      // l
            "$unit::T",                      // y
        ]
    );
    let unit_t = (scoped_path(&["$unit", "T"]), true);
    let unit_c = (scoped_path(&["$unit", "C"]), true);
    let expected: Vec<_> = data_types
        .iter()
        .filter(|text| text.starts_with("$unit::"))
        .map(|text| {
            if text.starts_with("$unit::C") {
                unit_c.clone()
            } else {
                unit_t.clone()
            }
        })
        .collect();
    assert_eq!(scoped, expected);
    // The scope is read in IEEE 1800 alone, and only as the first name of
    // the type, which a declared name follows; a `$unit::name` of an
    // expression is no type.
    assert!(!parse("module m; $unit::T x; endmodule\n").is_ok());
    for source in [
        "module m; $unit x; endmodule\n",
        "module m; pkg::$unit::T x; endmodule\n",
        "module m; $unit::T; endmodule\n",
    ] {
        assert!(!parse_systemverilog(source).is_ok(), "{source} is read");
    }
    let expression = ok("module m; initial $display($unit::x, $unit::T'(x)); endmodule\n");
    assert!(expression.syntax().descendant(DATA_TYPE).is_none());
    let path = ast::PathExpr::cast(
        expression
            .syntax()
            .descendants()
            .find(|inner| inner.kind() == PATH_EXPR && inner.text() == "$unit::x")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(path.segments().collect::<Vec<_>>(), ["$unit", "x"]);
    assert!(path.is_system());
}

/// `class_type` is a `ps_type_identifier` (§A.2.2.2), so the base of an
/// `extends` clause and the interface classes of an `implements` clause are
/// named through `$unit ::` as through a package (§8.13, §8.26).
#[test]
fn unit_scope_qualifies_a_base_class() {
    let parsed = ok(concat!(
        "class G; function new(int v); endfunction endclass\n",
        "interface class I; endclass\n",
        "class D extends $unit::G; endclass\n",
        "class E extends $unit::G (1); endclass\n",
        "class F implements $unit::I; endclass\n",
        "interface class J extends $unit::I, $unit::G; endclass\n",
    ));
    let classes: Vec<ast::ClassDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == CLASS_DECL)
        .map(ast::ClassDecl::from_syntax)
        .collect();
    assert_eq!(
        classes.iter().map(|class| class.name()).collect::<Vec<_>>(),
        [
            Some("G"),
            Some("I"),
            Some("D"),
            Some("E"),
            Some("F"),
            Some("J")
        ]
    );
    let bases = |class: &ast::ClassDecl| -> Vec<(String, Vec<String>, bool)> {
        class
            .extends()
            .chain(class.implements())
            .map(|base| {
                let path = base.path().unwrap();
                (
                    base.name().unwrap().to_owned(),
                    path.segments().collect(),
                    path.is_system(),
                )
            })
            .collect()
    };
    let g = ("G".to_owned(), scoped_path(&["$unit", "G"]), true);
    let i = ("I".to_owned(), scoped_path(&["$unit", "I"]), true);
    assert_eq!(bases(&classes[2]).as_slice(), std::slice::from_ref(&g));
    // The constructor arguments of the base follow its type.
    assert_eq!(
        classes[3].syntax().text(),
        "class E extends $unit::G (1); endclass"
    );
    assert_eq!(bases(&classes[3]).as_slice(), std::slice::from_ref(&g));
    assert!(classes[4].extends().next().is_none());
    assert_eq!(bases(&classes[4]).as_slice(), std::slice::from_ref(&i));
    assert_eq!(bases(&classes[5]), [i, g]);
    assert!(!parse_systemverilog("class D extends G::$unit; endclass\n").is_ok());
}

/// `class_scope` is `class_type ::` (§A.1.9), so a method declared outside
/// its class names the class through `$unit ::` (§8.24, A.1.4) as
/// `pk::G::f` names it through a package, and so does a constraint declared
/// outside the class (§18.5.11).
#[test]
fn unit_scope_qualifies_the_class_of_a_method_declared_outside_it() {
    let parsed = ok(concat!(
        "class G;\n",
        "  extern function int f();\n",
        "  extern task t();\n",
        "  extern function new();\n",
        "  int x;\n",
        "  extern constraint c;\n",
        "endclass\n",
        "function int $unit::G::f(); return 2; endfunction\n",
        "task $unit::G::t(); endtask\n",
        "function $unit::G::new(); endfunction\n",
        "function $unit::G::g(); return 1; endfunction\n",
        "constraint $unit::G::c { x > 0; }\n",
    ));
    let mut scoped = Vec::new();
    for declaration in parsed
        .syntax()
        .descendants()
        .filter(|node| matches!(node.kind(), FUNCTION_DECL | TASK_DECL))
    {
        let Some(path) = declaration
            .child_node(NAME)
            .and_then(|name| name.child_node(PATH_EXPR))
        else {
            continue;
        };
        let path = ast::PathExpr::cast(path).unwrap();
        scoped.push((
            declaration.kind(),
            path.segments().collect::<Vec<_>>(),
            path.is_system(),
        ));
    }
    let names = |segments: &[&str], kind| {
        (
            kind,
            segments
                .iter()
                .map(|segment| segment.to_string())
                .collect::<Vec<_>>(),
            true,
        )
    };
    assert_eq!(
        scoped,
        [
            names(&["$unit", "G", "f"], FUNCTION_DECL),
            names(&["$unit", "G", "t"], TASK_DECL),
            names(&["$unit", "G", "new"], FUNCTION_DECL),
            names(&["$unit", "G", "g"], FUNCTION_DECL),
        ]
    );
    let outside = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == CONSTRAINT_DECL)
        .find(|inner| inner.child_node(PATH_EXPR).is_some())
        .unwrap();
    assert_eq!(outside.text(), "constraint $unit::G::c { x > 0; }");
    let path = ast::PathExpr::cast(outside.child_node(PATH_EXPR).unwrap()).unwrap();
    assert_eq!(path.segments().collect::<Vec<_>>(), ["$unit", "G", "c"]);
    // The return type of the declaration is a type of its own, read in the
    // scope of the declaration, and the class may be named without `$unit`.
    let typed = ok(concat!(
        "typedef int T;\n",
        "class G; extern function T f(); endclass\n",
        "function $unit::T G::f(); return 1; endfunction\n",
    ));
    let function = typed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == FUNCTION_DECL)
        .find(|inner| inner.text().contains("$unit::T G::f"))
        .map(ast::FunctionDecl::from_syntax)
        .unwrap();
    assert_eq!(
        function.syntax().child_node(DATA_TYPE).unwrap().text(),
        "$unit::T"
    );
    assert_eq!(function.name(), Some("G"));
    assert!(!parse("module m; function $unit::G::f(); endfunction endmodule\n").is_ok());
    assert!(!parse_systemverilog(
        "class G; extern function int f(); endclass\nfunction int G::$unit::f(); endfunction\n"
    )
    .is_ok());
}

#[test]
fn unit_scoped_method_name_follows_the_complete_return_type() {
    for return_type in ["T", "$unit::T", "T [7:0]", "C#(1)", "C#(1)::T [7:0]", ""] {
        let source = format!("function {return_type} $unit::G::f(); return 1; endfunction");
        let parsed = ok(&source);
        let function = node(&parsed, FUNCTION_DECL);
        let ty = function.child_node(DATA_TYPE);
        assert_eq!(
            ty.as_ref().map(SyntaxNode::text),
            (!return_type.is_empty()).then_some(return_type),
            "{source}"
        );
        let name = function.child_node(NAME).unwrap();
        let path = ast::PathExpr::cast(name.child_node(PATH_EXPR).unwrap()).unwrap();
        assert_eq!(path.segments().collect::<Vec<_>>(), ["$unit", "G", "f"]);
    }
    assert!(!parse_systemverilog("function T $other::G::f(); endfunction").is_ok());
}

#[test]
fn assertions_properties_and_sequences() {
    // §A.6.15, §16.
    let parsed = ok(concat!(
        "module m;\n",
        "  logic clk, a, b, c, d;\n",
        "  assert #0 (a != 0) else $error(\"deferred\");\n",
        "  assert final (b != 0);\n",
        "  cover property (@(posedge clk) a ##1 b);\n",
        "  restrict property (@(posedge clk) a |-> b);\n",
        "  property p(x, untyped y);\n",
        "    int v;\n",
        "    @(posedge clk) disable iff (c) (a, v = d) |-> ##[1:3] b until_with y;\n",
        "  endproperty : p\n",
        "  sequence s;\n",
        "    @(posedge clk) a [*2:10] ##1 b[->2] ##1 c[=3] throughout d;\n",
        "  endsequence\n",
        "  initial begin : checks\n",
        "    assert (a) $display(\"ok\");\n",
        "    assume (b) else $error(\"bad\");\n",
        "    cover (c);\n",
        "    assert property (p(a, b)) else $error(\"p failed\");\n",
        "    expect (@(posedge clk) a ##1 b);\n",
        "    assert property (@(posedge clk) not ((a and b) or c intersect d within a\n",
        "                       |=> always s_eventually d ##[*] a));\n",
        "    assert property (@(posedge clk) if (a) b |-> c else d |=> a);\n",
        "    assert property (@(posedge clk) first_match(b ##1 c, v = d) |-> a);\n",
        "    assert property (@(posedge clk) a implies b iff c);\n",
        "  end : checks\n",
        "endmodule\n",
    ));
    let items: Vec<Item> = items(&parsed);
    // Two deferred immediate assertions, a cover, a restrict, a property
    // and a sequence.
    assert_eq!(items[1].kind(), IMMEDIATE_ASSERTION);
    let deferred = ast::ImmediateAssertion::from_syntax(items[1].syntax().clone());
    assert!(deferred.is_deferred() && !deferred.is_final());
    assert_eq!(deferred.kind(), ast::AssertionKind::Assert);
    assert_eq!(
        deferred.action().unwrap().fail().unwrap().syntax().text(),
        "$error(\"deferred\");"
    );
    assert!(deferred.action().unwrap().pass().is_none());
    let final_assertion = ast::ImmediateAssertion::from_syntax(items[2].syntax().clone());
    assert!(final_assertion.is_final());
    let cover = ast::ConcurrentAssertion::from_syntax(items[3].syntax().clone());
    assert!(!cover.is_sequence());
    assert_eq!(cover.kind(), ast::AssertionKind::Cover);
    assert!(
        cover.action().is_none(),
        "a `cover property` has no action block"
    );
    assert!(cover.body().is_some());
    assert_eq!(
        cover.spec().unwrap().expression().unwrap().text(),
        "a ##1 b"
    );
    let restrict = ast::ConcurrentAssertion::from_syntax(items[4].syntax().clone());
    assert_eq!(restrict.kind(), ast::AssertionKind::Restrict);
    assert_eq!(
        restrict.spec().unwrap().expression().unwrap().text(),
        "a |-> b"
    );
    let Item::Property(property) = &items[5] else {
        panic!("{:?}", items[5].kind());
    };
    assert_eq!(property.name(), Some("p"));
    assert_eq!(property.ports().unwrap().exprs().count(), 0);
    assert_eq!(property.variables().count(), 1);
    assert_eq!(property.end_label(), Some("p"));
    let spec = property.spec().unwrap();
    assert!(spec.has_disable());
    assert_eq!(spec.disable_condition().unwrap().text(), "c");
    let implication = match ast::expr_kind(spec.expression().unwrap().node().unwrap().clone()) {
        Some(ExprKind::Property(property_expr)) => property_expr,
        _ => panic!("not a property expression"),
    };
    assert_eq!(implication.operator(), Some("|->"));
    assert_eq!(implication.operands().len(), 2);
    let Item::Sequence(sequence) = &items[6] else {
        panic!("{:?}", items[6].kind());
    };
    assert_eq!(sequence.name(), Some("s"));
    assert_eq!(
        sequence.spec().unwrap().clock().unwrap().syntax().text(),
        "@(posedge clk)"
    );
    // The repetition of a sequence and the cycle delay.
    let repeats: Vec<ast::SequenceRepeat> = sequence
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == SEQUENCE_REPEAT)
        .map(ast::SequenceRepeat::from_syntax)
        .collect();
    assert_eq!(
        repeats
            .iter()
            .map(|repeat| repeat.kind())
            .collect::<Vec<_>>(),
        [Some("*"), Some("->"), Some("=")]
    );
    assert_eq!(repeats[0].range().count(), 2);
    assert!(!repeats[0].is_open());
    assert_eq!(repeats[1].count().unwrap().text(), "2");
    let statements = initial_statements(&parsed);
    assert_eq!(statements.len(), 9);
    assert!(matches!(statements[0].kind(), StmtKind::Immediate(_)));
    let StmtKind::Immediate(expect) = statements[4].kind() else {
        panic!("{:?}", statements[4].kind());
    };
    assert!(expect.syntax().text().starts_with("expect"));
    assert!(expect.action().unwrap().pass().unwrap().kind() == &StmtKind::Null);
    let StmtKind::Assertion(matched) = statements[7].kind() else {
        panic!("{:?}", statements[7].kind());
    };
    let first = match ast::expr_kind(
        matched
            .spec()
            .unwrap()
            .expression()
            .unwrap()
            .node()
            .unwrap()
            .descendants()
            .find(|inner| inner.kind() == FIRST_MATCH_EXPR)
            .unwrap(),
    ) {
        Some(ExprKind::FirstMatch(first)) => first,
        _ => panic!("no first_match"),
    };
    assert_eq!(first.sequence().unwrap().text(), "b ##1 c");
    assert_eq!(first.match_items().count(), 1);
    let StmtKind::Assertion(alternate) = statements[6].kind() else {
        panic!("{:?}", statements[6].kind());
    };
    // `iff` binds loosest and groups to the right, so its right operand is
    // `q implies p(a, b)`.
    // `iff` binds loosest: `a implies b iff c` is `(a implies b) iff c`.
    let StmtKind::Assertion(qualified) = statements[8].kind() else {
        panic!("{:?}", statements[8].kind());
    };
    let iff = ast::PropertyExpr::from_syntax(
        qualified
            .spec()
            .unwrap()
            .syntax()
            .children()
            .find(|node| node.kind() == PROPERTY_EXPR)
            .unwrap(),
    );
    assert_eq!(iff.operator(), Some("iff"));
    assert_eq!(iff.operands()[0].text(), "a implies b");
    assert_eq!(iff.operands()[1].text(), "c");
    // A prefix operator over an implication, and an `if` in a property.
    let conditional = alternate
        .spec()
        .unwrap()
        .syntax()
        .descendant(PROPERTY_IF)
        .unwrap();
    let conditional = ast::PropertyIf::from_syntax(conditional);
    assert_eq!(conditional.condition().unwrap().text(), "a");
    assert_eq!(conditional.branches().count(), 2);
    assert!(parsed.syntax().text() == parsed.source());
}

#[test]
fn clocking_blocks_and_their_statements() {
    // §A.1.4 `clocking_declaration`, §14.
    let parsed = ok(concat!(
        "module top(input clk, input a, output logic b);\n",
        "  global clocking gck @(posedge clk); endclocking\n",
        "  clocking ck @(posedge clk);\n",
        "    default input #10ns output #5ns;\n",
        "    input \\a , sample = a ^ b;\n",
        "    output #3ns b;\n",
        "    input posedge #1step output negedge #0 c;\n",
        "  endclocking : ck\n",
        "  default clocking ck;\n",
        "  initial begin\n",
        "    ck.b <= a;\n",
        "    ##5 b = 1;\n",
        "    @cb;\n",
        "    @cb b = 0;\n",
        "    ->> ev;\n",
        "    -> ev;\n",
        "    clocking ck;\n",
        "      ##2 b = 1;\n",
        "    endclocking\n",
        "  end\n",
        "endmodule\n",
    ));
    let items: Vec<Item> = items(&parsed);
    let Item::Clocking(global) = &items[0] else {
        panic!("{:?}", items[0].kind());
    };
    assert!(global.is_global());
    assert_eq!(global.name(), Some("gck"));
    let Item::Clocking(ck) = &items[1] else {
        panic!("{:?}", items[1].kind());
    };
    assert!(!ck.is_default() && !ck.is_global());
    assert_eq!(ck.name(), Some("ck"));
    assert_eq!(ck.event().unwrap().syntax().text(), "@(posedge clk)");
    assert_eq!(ck.end_label(), Some("ck"));
    let clocking_items: Vec<ast::ClockingItem> = ck.items().collect();
    assert_eq!(clocking_items.len(), 4);
    assert!(clocking_items[0].is_default());
    assert_eq!(clocking_items[0].skews().count(), 2);
    assert_eq!(clocking_items[0].signals().count(), 0);
    assert_eq!(clocking_items[1].direction(), Some("input"));
    assert_eq!(clocking_items[1].skews().count(), 0);
    let signals: Vec<_> = clocking_items[1].signals().collect();
    assert_eq!(signals.len(), 2);
    assert_eq!(signals[0].name(), Some(r"\a"));
    assert!(signals[0].value().is_none());
    assert_eq!(signals[1].name(), Some("sample"));
    assert_eq!(signals[1].value().unwrap().text(), "a ^ b");
    assert_eq!(clocking_items[2].direction(), Some("output"));
    assert_eq!(
        clocking_items[2]
            .skews()
            .next()
            .unwrap()
            .delay()
            .unwrap()
            .syntax()
            .text(),
        "#3ns"
    );
    assert!(clocking_items[3].is_input_output());
    assert_eq!(clocking_items[3].skews().count(), 2);
    assert_eq!(
        clocking_items[3]
            .skews()
            .map(|skew| skew.edge().unwrap().to_string())
            .collect::<Vec<_>>(),
        ["posedge", "negedge"]
    );
    let Item::Clocking(default) = &items[2] else {
        panic!("{:?}", items[2].kind());
    };
    assert!(default.is_default());
    assert!(default.event().is_none());
    let statements = initial_statements(&parsed);
    assert_eq!(statements.len(), 7);
    assert!(matches!(statements[0].kind(), StmtKind::Nonblocking(_)));
    let StmtKind::Cycle(delay, body) = statements[1].kind() else {
        panic!("{:?}", statements[1].kind());
    };
    assert_eq!(delay.count().unwrap().text(), "5");
    assert!(body.is_some());
    assert!(matches!(statements[2].kind(), StmtKind::Event(..)));
    let StmtKind::Trigger(trigger) = statements[4].kind() else {
        panic!("{:?}", statements[4].kind());
    };
    assert!(trigger.is_nonblocking());
    let StmtKind::Trigger(trigger) = statements[5].kind() else {
        panic!("{:?}", statements[5].kind());
    };
    assert!(!trigger.is_nonblocking());
    let StmtKind::ClockingBlock(block) = statements[6].kind() else {
        panic!("{:?}", statements[6].kind());
    };
    assert_eq!(block.name(), Some("ck"));
    assert_eq!(block.statements().count(), 1);
}

#[test]
fn a_trailing_comma_in_a_clocking_signal_list_requires_another_name() {
    let source = "module m; clocking cb @(clk); output a,; input b; endclocking endmodule";
    let parsed = round_trip(source);
    let [diagnostic] = parsed.diagnostics() else {
        panic!("expected one diagnostic: {}", parsed.render("test.sv"));
    };
    let semicolon = source.find(",;").unwrap() + 1;
    assert_eq!(diagnostic.message, "expected a name");
    assert_eq!(diagnostic.range.as_usize(), (semicolon, semicolon + 1));
}

#[test]
fn randomization_and_constraints() {
    // §18.5, §18.7, §18.16 and §18.17.
    let parsed = ok(concat!(
        "class C #(int W = 4);\n",
        "  rand int x, y;\n",
        "  randc bit [3:0] z[4];\n",
        "  constraint c {\n",
        "    soft x inside {[0:W], 9};\n",
        "    x dist { [1:2] := 5, 3 :/ 1 };\n",
        "    x > 0 -> { y < x; }\n",
        "    if (x == 1) y == 2; else if (x == 2) y == 3; else y == 4;\n",
        "    foreach (z[i]) z[i] != 0;\n",
        "    unique {x, y};\n",
        "    disable soft x;\n",
        "    solve x before y;\n",
        "  }\n",
        "  pure constraint pure_c;\n",
        "  extern constraint ext_c;\n",
        "  function void go();\n",
        "    int r;\n",
        "    r = std::randomize(x) with (x) { x < local::x; };\n",
        "    r = this.randomize() with { x > 0; };\n",
        "  endfunction\n",
        "endclass\n",
        "constraint C::ext_c { x >= 0; }\n",
        "module m;\n",
        "  int v;\n",
        "  function int F();\n",
        "    randcase\n",
        "      0: v = 5;\n",
        "      1: v = 10;\n",
        "      default: v = 0;\n",
        "    endcase\n",
        "    randsequence(main)\n",
        "      int pick : first := 1 | second := 0;\n",
        "      first : { v = 1; };\n",
        "      second : repeat (2) first;\n",
        "      void set(int n) : { if (n) v = n; else return; };\n",
        "    endsequence\n",
        "    return v;\n",
        "  endfunction\n",
        "endmodule\n",
    ));
    let constraints: Vec<ast::ConstraintDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == CONSTRAINT_DECL)
        .map(ast::ConstraintDecl::from_syntax)
        .collect();
    assert_eq!(
        constraints
            .iter()
            .map(|constraint| constraint.name())
            .collect::<Vec<_>>(),
        [Some("c"), Some("pure_c"), Some("ext_c"), Some("ext_c")]
    );
    let [c, pure, external, outside] = constraints.as_slice() else {
        unreachable!()
    };
    assert!(pure.is_pure() && pure.block().is_none());
    assert!(external.is_extern() && external.block().is_none());
    assert_eq!(outside.qualified_name().unwrap().text(), "C::ext_c");
    assert_eq!(outside.name(), Some("ext_c"));
    assert!(outside.block().is_some());
    let items: Vec<ast::ConstraintItem> = c.block().unwrap().items().collect();
    assert_eq!(items.len(), 8);
    assert!(items[0].is_soft());
    assert!(items[1].expression().is_some());
    assert!(items[2].set().is_some());
    assert!(items[3].conditional().is_some());
    assert!(items[4].conditional().is_some());
    assert!(items[6].is_disable_soft());
    assert_eq!(items[6].variables().next().unwrap().syntax().text(), "x");
    let solve = items[7].solve_before().unwrap();
    assert_eq!(solve.solved().len(), 1);
    assert_eq!(solve.before().len(), 1);
    let dist: Vec<ast::DistExpr> = items[1]
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == DIST_EXPR)
        .map(ast::DistExpr::from_syntax)
        .collect();
    assert_eq!(dist.len(), 1);
    let dist_items: Vec<ast::DistItem> = dist[0].items().collect();
    assert_eq!(dist_items.len(), 2);
    assert!(dist_items[0].range().is_some());
    assert_eq!(dist_items[0].weight().unwrap().text(), "5");
    assert!(!dist_items[0].is_proportional());
    assert_eq!(dist_items[1].value().unwrap().text(), "3");
    assert!(dist_items[1].is_proportional());
    let randcase =
        ast::RandcaseStmt::from_syntax(parsed.syntax().descendant(RANDCASE_STMT).unwrap());
    assert_eq!(randcase.items().count(), 2);
    let sequence =
        ast::RandsequenceStmt::from_syntax(parsed.syntax().descendant(RANDSEQUENCE_STMT).unwrap());
    assert_eq!(sequence.root(), Some("main"));
    let productions: Vec<ast::Production> = sequence.productions().collect();
    assert_eq!(productions.len(), 4);
    assert_eq!(
        productions[0]
            .data_type()
            .map(|data_type| data_type.text().to_string()),
        Some("int".to_string())
    );
    // The two alternatives, `first := 1 | second := 0`, and their weights.
    assert_eq!(
        productions[0]
            .item()
            .unwrap()
            .expressions()
            .map(|expression| expression.text().to_string())
            .collect::<Vec<_>>(),
        ["first", "1", "second", "0"]
    );
    assert_eq!(productions[1].item().unwrap().statements().count(), 1);
    assert_eq!(productions[3].name(), Some("set"));
    assert_eq!(productions[3].ports().unwrap().exprs().count(), 0);
    assert_eq!(productions[3].item().unwrap().statements().count(), 1);
}

#[test]
fn a_randsequence_keeps_its_parentheses_and_the_braces_of_its_statements() {
    // IEEE 1800-2017 §18.17 and Annex A: `randsequence ( [ name ] )
    // production { production } endsequence`. An empty selector still needs
    // its parentheses, and statements in a production stand in braces.
    let parsed = ok(concat!(
        "module m;\n",
        "  int x;\n",
        "  initial randsequence() main : { begin x = 1; end } ; endsequence\n",
        "  initial randsequence (start) first : { x = 1; }; second : { x = 2; }; endsequence\n",
        "endmodule\n",
    ));
    let sequences: Vec<ast::RandsequenceStmt> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == RANDSEQUENCE_STMT)
        .map(ast::RandsequenceStmt::from_syntax)
        .collect();
    assert_eq!(sequences.len(), 2);
    assert_eq!(sequences[0].root(), None);
    let empty: Vec<_> = sequences[0].productions().collect();
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].name(), Some("main"));
    let statements: Vec<_> = empty[0].item().unwrap().statements().collect();
    assert_eq!(statements.len(), 1);
    assert!(matches!(statements[0].kind(), StmtKind::Seq(_)));
    assert_eq!(sequences[1].root(), Some("start"));
    let named: Vec<_> = sequences[1].productions().collect();
    assert_eq!(
        named
            .iter()
            .map(|production| production.name().unwrap())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );

    // Without the parentheses the statement is reported once, at the name
    // of the first production, and the productions are still read.
    let source =
        "module m; initial randsequence a : { x = 1; }; b : { x = 2; }; endsequence endmodule";
    let reported = parse_systemverilog(source);
    assert_eq!(
        reported.diagnostics().len(),
        1,
        "{}",
        reported.render("t.sv")
    );
    assert_eq!(reported.diagnostics()[0].message, "expected `(`, found `a`");
    assert_eq!(
        reported.syntax().text(),
        source,
        "the tree does not round-trip"
    );
    let sequence = ast::RandsequenceStmt::from_syntax(node(&reported, RANDSEQUENCE_STMT));
    let productions: Vec<_> = sequence.productions().collect();
    assert_eq!(
        productions
            .iter()
            .map(|production| production.name().unwrap())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
}

#[test]
fn a_randsequence_requires_a_first_production() {
    for selector in ["()", "(first)"] {
        let source = format!("module m; initial randsequence{selector} endsequence endmodule");
        let parsed = parse_systemverilog(&source);
        let [diagnostic] = parsed.diagnostics() else {
            panic!("expected one diagnostic: {}", parsed.render("t.sv"));
        };
        assert_eq!(
            diagnostic.message,
            "expected a production, found `endsequence`"
        );
        assert_eq!(parsed.syntax().text_at(diagnostic.range), "endsequence");
        let sequence = ast::RandsequenceStmt::from_syntax(node(&parsed, RANDSEQUENCE_STMT));
        assert_eq!(sequence.productions().count(), 0);
        assert_eq!(parsed.syntax().text(), source);
    }
}

#[test]
fn a_bare_randsequence_block_leaves_the_next_production_intact() {
    for block in [
        "begin x = 1; end",
        "begin disable fork; end",
        "begin wait /* children */ fork; end",
        "fork : jobs begin wait fork; end fork ; join_none join_any : jobs",
        "begin : outer randsequence() sub : {}; endsequence end : outer",
        "fork randsequence() sub : rand join a b; a : {}; b : {}; endsequence join",
    ] {
        let source = format!(
            "module m; initial randsequence (p) p : {block} ; second : {{}}; endsequence endmodule"
        );
        let parsed = parse_systemverilog(&source);
        let [diagnostic] = parsed.diagnostics() else {
            panic!(
                "expected one diagnostic for {block}: {}",
                parsed.render("t.sv")
            );
        };
        let opener = block.split_whitespace().next().unwrap();
        assert_eq!(
            diagnostic.message,
            format!("expected a production item, found `{opener}`")
        );
        assert_eq!(node(&parsed, ERROR).text(), block);
        let sequence = ast::RandsequenceStmt::from_syntax(node(&parsed, RANDSEQUENCE_STMT));
        let names: Vec<_> = sequence
            .productions()
            .map(|p| p.name().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["p", "second"]);
        assert_eq!(parsed.syntax().text(), source);
    }
}

#[test]
fn a_branch_of_an_if_in_a_production_starts_a_compound_assignment() {
    // IEEE 1800-2017 §18.17: as the references read it, a branch of an `if`
    // in a production is a statement when it starts one, and a compound
    // assignment starts one as a plain assignment does (§11.4.1).
    for statement in ["x += 1", "x >>>= 2", "x <<= 2", "x = 1"] {
        let parsed = ok(&format!(
            "module m;\n  int x;\n  initial randsequence (p)\n    p : if (x) {statement}; else p;\n  endsequence\nendmodule\n"
        ));
        let assigns: Vec<_> = parsed
            .syntax()
            .descendants()
            .filter(|inner| inner.kind() == BLOCKING_ASSIGN)
            .map(|inner| inner.text().to_string())
            .collect();
        assert_eq!(assigns, [format!("{statement};")]);
    }
}

#[test]
fn covergroups_and_the_direct_programming_interface() {
    // §19 and §35.
    let parsed = ok(concat!(
        "module m;\n",
        "  logic [7:0] addr;\n",
        "  logic wr, rd;\n",
        "  covergroup cg @(posedge clk);\n",
        "    option.per_instance = 1;\n",
        "    type_option.comment = \"a\";\n",
        "    low: coverpoint addr iff (wr) {\n",
        "      bins low[] = {[0:63]};\n",
        "      bins one = 64;\n",
        "      wildcard bins wc = {?1?};\n",
        "      ignore_bins ig = {200, [201:255]};\n",
        "      illegal_bins bad = (0 => 255);\n",
        "      bins others = default;\n",
        "    }\n",
        "    cp_rd: coverpoint rd;\n",
        "    cross low, cp_rd {\n",
        "      bins hit = binsof(low) intersect {[0:63]} && binsof(cp_rd);\n",
        "    }\n",
        "  endgroup : cg\n",
        "  covergroup sampled with function sample(int x);\n",
        "    option.auto_bin_max = 4;\n",
        "  endgroup\n",
        "  covergroup with_args(int n) @(n);\n",
        "    x: coverpoint n;\n",
        "  endgroup\n",
        "  import \"DPI-C\" function void c_add(input int a, output int b);\n",
        "  import \"DPI-C\" context function int c_get();\n",
        "  import \"DPI-C\" pure function void c_pure();\n",
        "  import \"DPI-C\" c_name = function void c_named();\n",
        "  export \"DPI-C\" function sv_f;\n",
        "  export \"DPI-C\" task sv_t;\n",
        "  function void sv_f();\n",
        "  endfunction\n",
        "  task sv_t();\n",
        "  endtask\n",
        "endmodule\n",
    ));
    let covergroups: Vec<ast::CovergroupDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == COVERGROUP_DECL)
        .map(ast::CovergroupDecl::from_syntax)
        .collect();
    assert_eq!(
        covergroups
            .iter()
            .map(|group| group.name())
            .collect::<Vec<_>>(),
        [Some("cg"), Some("sampled"), Some("with_args")]
    );
    let [cg, sampled, with_args] = covergroups.as_slice() else {
        unreachable!()
    };
    assert_eq!(cg.end_label(), Some("cg"));
    assert!(cg.event().is_some());
    assert!(!cg.samples_with_function());
    assert_eq!(cg.options().count(), 2);
    let options: Vec<ast::CoverageOption> = cg.options().collect();
    assert!(!options[0].is_type_option());
    assert_eq!(options[0].name(), Some("per_instance"));
    assert!(options[1].is_type_option());
    let points: Vec<ast::CoverpointDecl> = cg.coverpoints().collect();
    assert_eq!(
        points.iter().map(|point| point.label()).collect::<Vec<_>>(),
        [Some("low"), Some("cp_rd")]
    );
    assert!(points[0].condition().is_some());
    let bins: Vec<ast::BinsDecl> = points[0].bins().collect();
    assert_eq!(bins.len(), 6);
    assert_eq!(
        bins.iter().map(|bins| bins.keyword()).collect::<Vec<_>>(),
        [
            Some("bins"),
            Some("bins"),
            Some("bins"),
            Some("ignore_bins"),
            Some("illegal_bins"),
            Some("bins")
        ]
    );
    assert!(bins[0].is_array());
    assert!(bins[2].is_wildcard());
    assert!(bins[5].is_default());
    assert_eq!(bins[1].values().next().unwrap().text(), "64");
    let crosses: Vec<ast::CrossDecl> = cg.crosses().collect();
    assert_eq!(crosses[0].identifiers(), ["low", "cp_rd"]);
    assert_eq!(crosses[0].bins().count(), 1);
    assert!(sampled.samples_with_function());
    assert!(sampled.event().is_none());
    assert_eq!(with_args.ports().unwrap().exprs().count(), 0);
    let imports: Vec<ast::DpiImportDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == DPI_IMPORT_DECL)
        .map(ast::DpiImportDecl::from_syntax)
        .collect();
    assert_eq!(imports.len(), 4);
    assert_eq!(imports[0].method().unwrap().name(), Some("c_add"));
    assert!(!imports[0].is_context() && !imports[0].is_pure());
    assert!(imports[1].is_context());
    assert!(imports[2].is_pure());
    assert_eq!(imports[3].c_name(), Some("c_name"));
    let exports: Vec<ast::DpiExportDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == DPI_EXPORT_DECL)
        .map(ast::DpiExportDecl::from_syntax)
        .collect();
    assert_eq!(exports.len(), 2);
    assert!(matches!(
        exports[0].method(),
        Some(ast::MethodBody::Function(_))
    ));
    assert!(matches!(
        exports[1].method(),
        Some(ast::MethodBody::Task(_))
    ));
}

#[test]
fn a_const_cast_reads_as_a_cast() {
    // `const' ( expression )` casts to a constant type (§6.24). Verilator
    // 5.054 accepts it; Icarus Verilog 13.0 reports a syntax error, on
    // `const'(3)` as on `const'(3 + n)` and `const'(n)`.
    let parsed = ok(concat!(
        "module m;\n",
        "  int n;\n",
        "  initial begin\n",
        "    n = const'(3);\n",
        "    n = int'(3);\n",
        "    n = const'(3 + n);\n",
        "    n = const'(n);\n",
        "  end\n",
        "endmodule\n",
    ));
    let casts: Vec<_> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == CAST_EXPR)
        .filter_map(ast::CastExpr::cast)
        .map(|cast| {
            (
                cast.type_text().map(str::to_owned),
                cast.expression().unwrap().text().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        casts,
        [
            (Some("const".to_owned()), "(3)".to_owned()),
            (Some("int".to_owned()), "(3)".to_owned()),
            (Some("const".to_owned()), "(3 + n)".to_owned()),
            (Some("const".to_owned()), "(n)".to_owned()),
        ]
    );
    // The type of the cast is `const` alone: `const signed'(3)` is no
    // cast of A.8.1, and both references reject it.
    assert!(
        !parse_systemverilog("module m; int n; initial n = const signed'(3); endmodule\n").is_ok()
    );
    // Verilog-2005 has no cast to a word: `const` names an identifier and
    // the apostrophe is no token of the language.
    assert!(!parse("module m; int n; initial n = const'(3); endmodule\n").is_ok());
}

#[test]
fn a_tagged_union_expression_takes_a_bare_payload() {
    // `tagged member [expression]` (§11.9): the payload stands bare, in
    // parentheses or as an assignment pattern. Neither reference reads
    // tagged unions: Icarus Verilog 13.0 reports a syntax error and
    // Verilator 5.054 reports them unsupported, for the typedef itself.
    let parsed = ok(concat!(
        "typedef union tagged { void Empty; int Word; struct { int x; int y; } P; } u;\n",
        "module m;\n",
        "  u v;\n",
        "  int x, r;\n",
        "  initial begin\n",
        "    v = tagged Word 5;\n",
        "    v = tagged Word (x + 1);\n",
        "    v = tagged Word -1;\n",
        "    v = tagged Empty;\n",
        "    v = tagged P '{ x: 1, y: 2 };\n",
        "    r = f(tagged Word 1, x);\n",
        "    if (v == tagged Word 1) r = 1;\n",
        // A tagged pattern under `matches` is read by the pattern rules,
        // and keeps the same payload nodes.
        "    if (v matches tagged Word 5) r = 2;\n",
        "    if (v matches tagged Word (1)) r = 2;\n",
        "  end\n",
        "endmodule\n",
    ));
    let tagged: Vec<ast::TaggedExpr> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == TAGGED_EXPR)
        .filter_map(ast::TaggedExpr::cast)
        .collect();
    assert_eq!(
        tagged.iter().map(|t| t.text()).collect::<Vec<_>>(),
        [
            "tagged Word 5",
            "tagged Word (x + 1)",
            "tagged Word -1",
            "tagged Empty",
            "tagged P '{ x: 1, y: 2 }",
            "tagged Word 1",
            "tagged Word 1",
            "tagged Word 5",
            "tagged Word (1)",
        ]
    );
    assert_eq!(
        tagged
            .iter()
            .map(|t| t.member().unwrap().name().unwrap().to_owned())
            .collect::<Vec<_>>(),
        ["Word", "Word", "Word", "Empty", "P", "Word", "Word", "Word", "Word"]
    );
    assert_eq!(
        tagged
            .iter()
            .map(|t| t.value().map(|value| value.text().to_owned()))
            .collect::<Vec<_>>(),
        [
            Some("5".to_owned()),
            Some("(x + 1)".to_owned()),
            Some("-1".to_owned()),
            None,
            Some("'{ x: 1, y: 2 }".to_owned()),
            Some("1".to_owned()),
            Some("1".to_owned()),
            Some("5".to_owned()),
            Some("(1)".to_owned()),
        ]
    );
    // The payload is an expression of the tree, its parentheses its own.
    assert_eq!(
        tagged
            .iter()
            .map(|t| t.value().map(|v| v.node().unwrap().kind()))
            .collect::<Vec<_>>(),
        [
            Some(NUMBER),
            Some(PAREN_EXPR),
            Some(UNARY_EXPR),
            None,
            Some(ASSIGN_PATTERN),
            Some(NUMBER),
            Some(NUMBER),
            Some(NUMBER),
            Some(PAREN_EXPR),
        ]
    );
    let pattern = ast::AssignPattern::cast(tagged[4].value().unwrap().node().unwrap().clone());
    assert_eq!(pattern.unwrap().items().count(), 2);
}

#[test]
fn a_pattern_guard_keeps_the_match_with_its_guard() {
    // `expression matches pattern &&& expression` (§12.6.3): the guard is
    // part of the `matches` expression, and each term after `&&&` is a whole
    // expression (§A.6.6): `v matches 1 &&& x > 0 || y` guards with
    // `x > 0 || y`. Verilator 5.054 reports the expression unsupported,
    // and Icarus Verilog 13.0 reads neither `matches` nor tagged unions.
    let parsed = ok(concat!(
        "typedef union tagged { int Word; chandle Ref; } u;\n",
        "module m;\n",
        "  u v;\n",
        "  int x, y, r;\n",
        "  initial begin\n",
        "    if (v matches tagged Word .x &&& (x > 0)) ;\n",
        "    if (v matches 1 &&& x > 0 || y) ;\n",
        "    if (v matches 1 &&& x > 0 &&& y) ;\n",
        "    if (v matches 1 &&& x > 0 ? x : y) ;\n",
        "    if (v matches 1 && &y) ;\n",
        "    if (v matches 1 &&& \"x\") ;\n",
        "    if (x &&& y) ;\n",
        "    if (x &&& v matches 1 &&& y) ;\n",
        "    r = x &&& y ? 1 : 2;\n",
        "    case (v) matches\n",
        "      tagged Word .x &&& (x > 0): r = 1;\n",
        "      default: ;\n",
        "    endcase\n",
        "  end\n",
        "endmodule\n",
    ));
    let matches: Vec<ast::MatchesExpr> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == MATCHES_EXPR)
        .filter_map(ast::MatchesExpr::cast)
        .collect();
    assert_eq!(
        matches.iter().map(|m| m.text()).collect::<Vec<_>>(),
        [
            "v matches tagged Word .x &&& (x > 0)",
            "v matches 1 &&& x > 0 || y",
            "v matches 1 &&& x > 0 &&& y",
            "v matches 1 &&& x > 0",
            // `&& &y` is the operator `&&` with a reduction, outside the
            // `matches` expression.
            "v matches 1",
            "v matches 1 &&& \"x\"",
            // In a term after `&&&` a `matches` leaves the next `&&&` to
            // the predicate.
            "v matches 1",
        ]
    );
    assert_eq!(matches[0].operand().unwrap().text(), "v");
    assert_eq!(matches[0].pattern().unwrap().text(), "tagged Word .x");
    let guards = |m: &ast::MatchesExpr| -> Vec<String> {
        m.guards().map(|guard| guard.text().to_owned()).collect()
    };
    assert_eq!(guards(&matches[0]), ["(x > 0)"]);
    // The guard is the whole expression after `&&&`.
    assert_eq!(guards(&matches[1]), ["x > 0 || y"]);
    assert_eq!(matches[1].guard().unwrap().text(), "x > 0 || y");
    assert_eq!(guards(&matches[2]), ["x > 0", "y"]);
    assert_eq!(guards(&matches[3]), ["x > 0"]);
    assert!(matches[4].guard().is_none());
    // A string literal is a present guard.
    assert_eq!(
        matches[5].guard().unwrap().string().unwrap().text(),
        "\"x\""
    );
    assert!(matches[6].guard().is_none());
    // The conditional operator takes the predicate as its condition.
    let conditional = node(&parsed, CONDITIONAL_EXPR);
    assert_eq!(conditional.text(), "v matches 1 &&& x > 0 ? x : y");
    assert_eq!(
        ast::exprs(&conditional)
            .map(|operand| operand.text().to_owned())
            .collect::<Vec<_>>(),
        ["v matches 1 &&& x > 0", "x", "y"]
    );
    // A predicate of plain terms is a node of its own, in an `if` and in
    // front of `?`.
    let predicates: Vec<Vec<String>> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == COND_PREDICATE)
        .filter_map(ast::CondPredicate::cast)
        .map(|predicate| predicate.terms().map(|t| t.text().to_owned()).collect())
        .collect();
    assert_eq!(
        predicates,
        [
            vec!["x", "y"],
            vec!["x", "v matches 1", "y"],
            vec!["x", "y"],
        ]
    );
    // A case arm's guard is the same node, apart from the arm's patterns.
    let arm = ast::CaseItem::cast(node(&parsed, CASE_ITEM)).unwrap();
    assert_eq!(
        arm.patterns()
            .map(|pattern| pattern.text().to_owned())
            .collect::<Vec<_>>(),
        ["tagged Word .x"]
    );
    assert_eq!(arm.guard().unwrap().text(), "(x > 0)");
    assert_eq!(arm.statement().unwrap().text(), "r = 1;");
    // `&&&` joins the terms of a predicate only: `x &&& y` is no
    // expression elsewhere, as both references refuse it.
    assert!(
        !parse_systemverilog("module m; int x, y, r; initial r = x &&& y; endmodule\n").is_ok()
    );
}

#[test]
fn conditional_predicate_terms_keep_complete_expressions() {
    for (predicate, expected) in [
        (
            "a ? b : c &&& d",
            [(CONDITIONAL_EXPR, "a ? b : c"), (PATH_EXPR, "d")],
        ),
        ("a &&& b -> c", [(PATH_EXPR, "a"), (BINARY_EXPR, "b -> c")]),
        (
            "a -> b &&& c <-> d",
            [(BINARY_EXPR, "a -> b"), (BINARY_EXPR, "c <-> d")],
        ),
        (
            "a || b matches 1 &&& c",
            [(BINARY_EXPR, "a || b matches 1"), (PATH_EXPR, "c")],
        ),
    ] {
        let parsed = ok(&format!(
            "module m; bit a,b,c,d; initial if ({predicate}) ; endmodule"
        ));
        let branch = ast::IfStmt::cast(node(&parsed, IF_STMT)).unwrap();
        let condition = ast::expr_of(branch.condition().unwrap()).unwrap();
        let predicate = ast::CondPredicate::cast(condition.node().unwrap().clone()).unwrap();
        let terms: Vec<_> = predicate.terms().collect();
        assert_eq!(
            terms
                .iter()
                .map(|t| (t.node().unwrap().kind(), t.text()))
                .collect::<Vec<_>>(),
            expected
        );
    }
    // The question mark still owns its predicate after a long second term.
    let guard = vec!["b"; 260].join(" + ");
    let parsed = ok(&format!(
        "module m; bit a,b; initial a = a &&& {guard} ? 1 : 0; endmodule"
    ));
    let ternary = ast::ConditionalExpr::cast(node(&parsed, CONDITIONAL_EXPR)).unwrap();
    let predicate = ast::CondPredicate::cast(ternary.condition().unwrap()).unwrap();
    assert_eq!(predicate.terms().nth(1).unwrap().text(), guard);
}

#[test]
fn literals_keep_their_roles_in_predicates() {
    let parsed = ok(r#"module m; string s; bit x; initial begin
        if ("ok" &&& x) ;
        if ("left" matches "ok" &&& "guard") ;
        if (s matches "ok" &&& x) ;
    end endmodule"#);
    let predicate = ast::CondPredicate::cast(node(&parsed, COND_PREDICATE)).unwrap();
    let terms: Vec<_> = predicate.terms().collect();
    assert_eq!(terms.len(), 2);
    assert_eq!(terms[0].string().unwrap().text(), r#""ok""#);
    assert_eq!(terms[1].text(), "x");
    let matches: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::MatchesExpr::cast)
        .map(|m| {
            (
                m.operand().unwrap().text().to_owned(),
                m.pattern().unwrap().text().to_owned(),
                m.guard().unwrap().text().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        matches,
        [
            (r#""left""#.into(), r#""ok""#.into(), r#""guard""#.into()),
            ("s".into(), r#""ok""#.into(), "x".into()),
        ]
    );
}

#[test]
fn wait_order_accepts_root_qualified_events() {
    let parsed = ok("module top; event a,b; initial wait_order($root.top.a,b); endmodule");
    let wait = ast::WaitOrderStmt::cast(node(&parsed, WAIT_ORDER_STMT)).unwrap();
    assert_eq!(
        wait.events()
            .map(|event| event.text().to_owned())
            .collect::<Vec<_>>(),
        ["$root.top.a", "b"]
    );
    assert_eq!(
        wait.events().next().unwrap().segments().collect::<Vec<_>>(),
        ["$root", "top", "a"]
    );
    for path in ["$root", "$root.", "$display.top.a", "top.$root.a"] {
        assert!(!parse_systemverilog(&format!(
            "module top; initial wait_order({path}); endmodule"
        ))
        .is_ok());
    }
}

#[test]
fn a_keyword_literal_is_a_present_tagged_payload() {
    let parsed = ok(concat!(
        "module m;\n",
        "  typedef union tagged { void None; chandle Ref; } u_t;\n",
        "  u_t a, b;\n",
        "  initial begin\n",
        "    a = tagged Ref null;\n",
        "    b = tagged None;\n",
        "  end\n",
        "endmodule\n",
    ));
    let values: Vec<Option<String>> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == TAGGED_EXPR)
        .filter_map(ast::TaggedExpr::cast)
        .map(|tagged| tagged.value().map(|value| value.text().to_owned()))
        .collect();
    assert_eq!(values, [Some("null".to_owned()), None]);
}

#[test]
fn edge_is_an_edge_identifier_of_a_path_in_systemverilog() {
    // IEEE 1800 A.7.4: `edge_identifier ::= posedge | negedge | edge`.
    // Read as Verilog-2005 the text keeps the two edges that parser read
    // before, and `edge` there is a syntax error.
    let source =
        "module m (input clk, d, output reg q); specify (edge clk => (q : d)) = (1, 2); endspecify endmodule";
    let parsed = ok(source);
    let path = ast::PathDesc::cast(node(&parsed, PATH_DESC)).unwrap();
    assert_eq!(path.edge(), Some("edge"));
    assert_eq!(path.edge_node().unwrap().text(), "edge");
    assert_eq!(
        path.inputs()
            .map(|terminal| terminal.name().unwrap().to_string())
            .collect::<Vec<_>>(),
        ["clk"]
    );
    assert_eq!(path.data_source().unwrap().text(), "d");
    assert!(!parse(source).is_ok());
}

#[test]
fn a_timing_check_event_takes_a_condition_after_triple_ampersand() {
    // `$setup(d, posedge clk &&& en, 1)` (IEEE 1364 §A.7.5.2) reads in both
    // languages; Icarus Verilog 13.0 accepts it in `-g2005` and `-g2012`.
    let source = concat!(
        "module m(input d, clk, en);\n",
        "  specify\n",
        "    $setup(d, posedge clk &&& en, 1);\n",
        "    $hold(posedge clk &&& ~en, d, 1);\n",
        "    $setup(d &&& en ? d : clk, posedge clk &&& en ? clk : d, 1);\n",
        "  endspecify\n",
        "endmodule\n",
    );
    for parsed in [ok(source), parse(source)] {
        assert!(parsed.is_ok(), "{}", parsed.render("test.v"));
        let conditions: Vec<String> = parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == TIMING_CONDITION)
            .map(|node| node.text().to_owned())
            .collect();
        assert_eq!(
            conditions,
            ["&&& en", "&&& ~en", "&&& en ? d : clk", "&&& en ? clk : d"]
        );
    }
    let parsed = ok("module m(input clk, d, en); specify $width(posedge clk, en &&& d ? 1 : 2); endspecify endmodule");
    assert_eq!(node(&parsed, COND_PREDICATE).text(), "en &&& d");
    assert!(parsed.syntax().descendant(TIMING_CONDITION).is_none());
}

/// `edge [ descriptor { , descriptor } ]` before the event of a timing
/// check argument is the `edge_control_specifier` of IEEE 1364-2005
/// A.7.5.3 and IEEE 1800 A.7.5.3: a list of the ten edge descriptors,
/// `01`, `10`, `0x`, `x1`, `1x`, `x0`, `0z`, `z1`, `1z` and `z0`, of which
/// the lexer reads a digit followed by a letter as a number and a name.
/// Icarus Verilog 13.0 and Verilator 5.054 read the list alike, in `-g2012`
/// and in `-g2005`, with a `&&&` condition after the event. Malformed
/// descriptor lists and `edge` in a limit argument (A.7.5.2) produce one
/// diagnostic and preserve the following timing check. IEEE 1800 A.7.5.3
/// also allows bare `edge` before an event. IEEE 1364-2005 requires the list.
/// The `x` and `z` of A.7.5.3's `z_or_x` are accepted in either case.
#[test]
fn an_edge_control_specifier_qualifies_the_event_of_a_timing_check_argument() {
    // The reported form, a comma-separated list with every descriptor, and
    // the ordinary edges and the `&&&` conditions beside them.
    let source = concat!(
        "module m(input a, b, en);\n",
        "  specify\n",
        "    $setup(edge[01] a, posedge b, 1);\n",
        "    $hold(posedge b, edge [01, 10] a, 2);\n",
        "    $period(edge[01, 10, 0x, x1, 1x, x0, 0z, z1, 1z, z0] a, 3);\n",
        "    $width(edge[10, 01] a &&& en, 4);\n",
        "    $setup(edge[0X, X1, 1Z, Z0, 1X, X0, 0Z, Z1] a, posedge b, 5);\n",
        "    $setup(d, negedge b, 1);\n",
        "  endspecify\n",
        "endmodule\n",
    );
    for language in [Language::SystemVerilog, Language::Verilog2005] {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("test.v"));
        assert_eq!(
            parsed.syntax().text(),
            source,
            "the tree does not round-trip"
        );
        let lists: Vec<String> = parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == EDGE_CONTROL_SPECIFIER)
            .filter_map(ast::EdgeControlSpecifier::cast)
            .map(|specifier| {
                specifier
                    .descriptors()
                    .map(|descriptor| descriptor.text().to_owned())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert_eq!(
            lists,
            [
                "01",
                "01 10",
                "01 10 0x x1 1x x0 0z z1 1z z0",
                "10 01",
                "0X X1 1Z Z0 1X X0 0Z Z1",
            ],
            "{language:?}"
        );
        // The list is part of the event argument it qualifies, and each
        // argument keeps its bounds.
        let arguments: Vec<Vec<String>> = parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == TIMING_CHECK)
            .map(|check| {
                check
                    .descendant(ARG_LIST)
                    .expect("an argument list")
                    .child_nodes(ARG)
                    .map(|arg| arg.text().to_owned())
                    .collect()
            })
            .collect();
        let expected: [&[&str]; 6] = [
            &["edge[01] a", "posedge b", "1"],
            &["posedge b", "edge [01, 10] a", "2"],
            &["edge[01, 10, 0x, x1, 1x, x0, 0z, z1, 1z, z0] a", "3"],
            &["edge[10, 01] a &&& en", "4"],
            &["edge[0X, X1, 1Z, Z0, 1X, X0, 0Z, Z1] a", "posedge b", "5"],
            &["d", "negedge b", "1"],
        ];
        assert_eq!(arguments, expected, "{language:?}");
        assert_eq!(
            node(&parsed, TIMING_CONDITION).text(),
            "&&& en",
            "{language:?}"
        );
    }

    // Each malformed list or edge control in a limit argument has one
    // diagnostic. The tree retains the descriptors, any skipped tokens,
    // and the following timing check.
    const DESCRIPTOR: &str = "expected an edge descriptor (`01`, `10`, `0x`, `x1`, `1x`, `x0`, \
                              `0z`, `z1`, `1z` or `z0`, with `x` and `z` in either case), found ";
    /// A refused form: the check as written, the token the diagnostic
    /// names, the diagnostic, the descriptors read before it, and what the
    /// recovery skips.
    struct Refused {
        check: &'static str,
        at: &'static str,
        message: String,
        descriptors: &'static [&'static str],
        skipped: &'static [&'static str],
    }
    let refused = [
        Refused {
            check: "$setup(edge[2] a, posedge b, 1);",
            at: "2",
            message: format!("{DESCRIPTOR}`2`"),
            descriptors: &[],
            skipped: &["2"],
        },
        Refused {
            check: "$setup(edge[0 x] a, posedge b, 1);",
            at: "0 x",
            message: format!("{DESCRIPTOR}`0 x`"),
            descriptors: &[],
            skipped: &["0 x"],
        },
        Refused {
            check: "$setup(edge[2 /* not\n one */ a] b, posedge c, 1);",
            at: "2 /*",
            message: format!("{DESCRIPTOR}`2 /* not one */ a`"),
            descriptors: &[],
            skipped: &["2 /* not\n one */ a"],
        },
        Refused {
            check: "$setup(edge[] a, posedge b, 1);",
            at: "]",
            message: format!("{DESCRIPTOR}`]`"),
            descriptors: &[],
            skipped: &[],
        },
        Refused {
            check: "$setup(edge[01,] a, posedge b, 1);",
            at: "]",
            message: format!("{DESCRIPTOR}`]`"),
            descriptors: &["01"],
            skipped: &[],
        },
        Refused {
            check: "$setup(edge[01 10, z0] a, posedge b, 1);",
            at: "10",
            message: "expected `,` or `]` after an edge descriptor, found `10`".to_owned(),
            descriptors: &["01", "z0"],
            skipped: &["10"],
        },
        Refused {
            check: "$setup(edge[01, 10 01] a, posedge b, 1);",
            at: "01] a",
            message: "expected `,` or `]` after an edge descriptor, found `01`".to_owned(),
            descriptors: &["01", "10"],
            skipped: &["01"],
        },
        Refused {
            check: "$width(posedge a, edge[01] b);",
            at: "edge[01]",
            message: "an `edge [ ... ]` list qualifies an event argument of a timing check alone"
                .to_owned(),
            descriptors: &[],
            skipped: &["edge[01] b);"],
        },
        Refused {
            check: "$width(posedge a, edge);",
            at: "edge);",
            message: "`edge` qualifies an event argument of a timing check alone".to_owned(),
            descriptors: &[],
            skipped: &["edge);"],
        },
    ];
    for Refused {
        check,
        at,
        message,
        descriptors,
        skipped,
    } in refused
    {
        let source = format!(
            "module m(input a, b);\n  specify\n    {check}\n    $hold(posedge b, a, 2);\n  endspecify\nendmodule\n"
        );
        let (line, column) = position(&source, at);
        for language in [Language::SystemVerilog, Language::Verilog2005] {
            let parsed = language.parse(&source);
            assert_eq!(
                parsed.syntax().text(),
                source,
                "the tree does not round-trip: {check}"
            );
            assert_eq!(
                parsed.render("test.v"),
                format!("test.v:{line}:{column}: error: {message}\n"),
                "{check} read as {language:?}"
            );
            let checks: Vec<String> = parsed
                .syntax()
                .descendants()
                .filter(|node| node.kind() == TIMING_CHECK)
                .map(|node| node.text().to_owned())
                .collect();
            assert_eq!(
                checks.len(),
                2,
                "{check}: the timing check after it is read"
            );
            assert_eq!(
                checks[0], check,
                "{check}: the malformed timing check is kept"
            );
            assert_eq!(checks[1], "$hold(posedge b, a, 2);", "{check}");
            let read: Vec<String> = parsed
                .syntax()
                .descendants()
                .filter(|node| node.kind() == EDGE_DESCRIPTOR)
                .map(|node| node.text().to_owned())
                .collect();
            assert_eq!(read, descriptors, "{check}");
            let errors: Vec<String> = parsed
                .syntax()
                .descendant(TIMING_CHECK)
                .expect("the refused timing check")
                .descendants()
                .filter(|node| node.kind() == ERROR)
                .map(|node| node.text().to_owned())
                .collect();
            assert_eq!(errors, skipped, "{check}");
        }
    }

    // A bare `edge` before an event argument: IEEE 1800 A.7.5.3 lists it
    // beside the `edge [ ... ]` list, so SystemVerilog reads it, with the
    // event and the argument after it kept; IEEE 1364-2005 gives the event
    // control the list alone, and refuses it once, skipping the rest of the
    // check.
    let source = concat!(
        "module m(input a, b);\n",
        "  specify\n",
        "    $setup(edge a, posedge b, 1);\n",
        "    $hold(posedge b, a, 2);\n",
        "  endspecify\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    assert!(parsed.is_ok(), "{}", parsed.render("test.sv"));
    assert_eq!(parsed.syntax().text(), source);
    let arguments: Vec<String> = parsed
        .syntax()
        .descendant(TIMING_CHECK)
        .expect("a timing check")
        .descendant(ARG_LIST)
        .expect("an argument list")
        .child_nodes(ARG)
        .map(|arg| arg.text().to_owned())
        .collect();
    assert_eq!(arguments, ["edge a", "posedge b", "1"]);
    assert_eq!(
        parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == TIMING_CHECK)
            .count(),
        2
    );
    let (line, column) = position(source, "edge a");
    let parsed = Language::Verilog2005.parse(source);
    assert_eq!(parsed.syntax().text(), source);
    assert_eq!(
        parsed.render("test.v"),
        format!(
            "test.v:{line}:{column}: error: `edge` in a timing check takes its edge descriptors in brackets, as `edge [01, 10]`\n"
        )
    );
    let checks: Vec<String> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == TIMING_CHECK)
        .map(|node| node.text().to_owned())
        .collect();
    assert_eq!(checks.len(), 2);
    assert_eq!(checks[1], "$hold(posedge b, a, 2);");
}

#[test]
fn a_null_action_ends_wait_order_before_the_else_of_the_enclosing_if() {
    let parsed = ok(concat!(
        "module m;\n",
        "  event a, b;\n",
        "  int x, en;\n",
        "  initial if (en) wait_order(a, b); else x = 1;\n",
        "endmodule\n",
    ));
    let wait = node(&parsed, WAIT_ORDER_STMT);
    assert_eq!(wait.text(), "wait_order(a, b);");
    let branch = node(&parsed, IF_STMT);
    assert!(branch.text().ends_with("else x = 1;"));
    let direct: Vec<SyntaxKind> = branch
        .children_with_tokens()
        .filter_map(|element| element.into_token())
        .map(|token| token.kind())
        .collect();
    assert!(direct.contains(&KW_else));
}

#[test]
fn wait_order_events_may_select_instances() {
    let parsed = ok(concat!(
        "module child; event ready; endmodule\n",
        "module m;\n",
        "  child u[1:0]();\n",
        "  initial wait_order(u[0].ready, u[1].ready);\n",
        "endmodule\n",
    ));
    let wait = ast::WaitOrderStmt::cast(node(&parsed, WAIT_ORDER_STMT)).unwrap();
    assert_eq!(
        wait.events()
            .map(|event| event.syntax().text().to_owned())
            .collect::<Vec<_>>(),
        ["u[0].ready", "u[1].ready"]
    );
}

#[test]
fn wait_order_waits_for_its_events_in_order() {
    // `wait_order ( event {, event} ) action_block` (§15.5.4): the action
    // is a statement, or one followed by `else` and another. Verilator
    // 5.054 reports the statement unsupported and Icarus Verilog 13.0 a
    // syntax error, on each of the four forms.
    let parsed = ok(concat!(
        "module m;\n",
        "  event a, b, c;\n",
        "  int r;\n",
        "  initial begin\n",
        "    wait_order(a, b);\n",
        "    wait_order(a, b, c) r = 1; else r = 0;\n",
        "    wait_order(a, b) else r = 2;\n",
        "    wait_order(top.a, b) begin r = 3; end\n",
        "  end\n",
        "endmodule\n",
    ));
    let block = ast::SeqBlock::cast(node(&parsed, SEQ_BLOCK)).unwrap();
    let shapes: Vec<&str> = block.statements().map(|stmt| stmt.kind().name()).collect();
    assert_eq!(
        shapes,
        ["wait-order", "wait-order", "wait-order", "wait-order"]
    );
    let orders: Vec<ast::WaitOrderStmt> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .syntax()
        .descendants()
        .filter(|node| node.kind() == WAIT_ORDER_STMT)
        .filter_map(ast::WaitOrderStmt::cast)
        .collect();
    assert_eq!(orders.len(), 4);
    let events = |at: usize| -> Vec<String> {
        orders[at]
            .events()
            .map(|event| event.text().to_owned())
            .collect()
    };
    assert_eq!(events(0), ["a", "b"]);
    assert_eq!(events(1), ["a", "b", "c"]);
    assert_eq!(events(3), ["top.a", "b"]);
    let actions: Vec<(Option<String>, Option<String>)> = orders
        .iter()
        .map(|order| {
            (
                order.action().map(|stmt| stmt.text().to_owned()),
                order.else_action().map(|stmt| stmt.text().to_owned()),
            )
        })
        .collect();
    assert_eq!(
        actions,
        [
            (None, None),
            (Some("r = 1;".to_owned()), Some("r = 0;".to_owned())),
            (None, Some("r = 2;".to_owned())),
            (Some("begin r = 3; end".to_owned()), None),
        ]
    );
    assert!(matches!(
        orders[1].else_action().unwrap().kind(),
        StmtKind::Blocking(_)
    ));
    assert!(matches!(
        orders[3].action().unwrap().kind(),
        StmtKind::Seq(_)
    ));
    // An empty action is the null statement, not a statement of the view.
    assert_eq!(node(&parsed, NULL_STMT).text(), ";");
    // The events are separated by commas, and the header closes.
    assert!(
        !parse_systemverilog("module m; event a, b; initial wait_order(a b); endmodule\n").is_ok()
    );
    // Verilog-2005 has no such keyword: the same text calls a task.
    let verilog = parse("module m; event a, b; initial wait_order(a, b); endmodule\n");
    assert!(verilog.is_ok());
    assert_eq!(node(&verilog, TASK_ENABLE).text(), "wait_order(a, b);");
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
        let parse = parse_systemverilog(source);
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
        let parse = parse_systemverilog(source);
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

// ---- review of #155: regressions through the public parser and view ------

/// The expression of the first `sequence`/`property` declaration of `body`
/// in a module, as the typed view gives it.
fn assertion_expr(body: &str, kind: SyntaxKind) -> Expr {
    let parsed = ok(&format!(
        "module m(input clk, a, b, c);\n{body}\nendmodule\n"
    ));
    let spec = node(&parsed, kind);
    let spec = ast::PropertySpec::cast(spec.descendant(PROPERTY_SPEC).unwrap()).unwrap();
    spec.expression().expect("an expression")
}

fn sequence_view(expr: &Expr) -> ast::SequenceExpr {
    match expr {
        Expr::Node(ExprKind::Sequence(sequence)) => sequence.clone(),
        other => panic!("not a sequence expression: {}", other.text()),
    }
}

#[test]
fn a_scoped_constant_is_a_value_in_a_parameter_default() {
    let parsed = ok("package p; parameter int N = 2; endpackage\n\
         module m; localparam int X = p::N + 1; parameter int Y = p::N; endmodule\n");
    let text = dump(&parsed.syntax());
    assert!(text.contains("BINARY_EXPR"), "p::N + 1 is a sum:\n{text}");
    // A type parameter still takes a scoped type.
    ok("package p; typedef int t; endpackage\nmodule m; parameter type T = p::t; endmodule\n");
    // A list that continues a `type` parameter keeps reading types, and the
    // next declaration reads values again.
    ok(
        "package p; parameter int N = 2; typedef int t; endpackage\n\
        module m #(parameter type A = int, B = p::t, parameter C = p::N + 1, D = p::N + 2)();\n\
        localparam type X = int, Y = p::t; parameter M = p::N + 1; endmodule\n",
    );
}

#[test]
fn and_binds_tighter_than_or_in_a_sequence() {
    let top = assertion_expr("sequence s; a or b and c; endsequence", SEQUENCE_DECL);
    let top = sequence_view(&top);
    assert_eq!(top.operator(), Some("or"));
    let operands = top.operands();
    assert_eq!(operands.len(), 2);
    assert_eq!(operands[0].text(), "a");
    assert_eq!(sequence_view(&operands[1]).operator(), Some("and"));
    // `a and b or c` groups the other way.
    let top = assertion_expr("sequence s; a and b or c; endsequence", SEQUENCE_DECL);
    let top = sequence_view(&top);
    assert_eq!(top.operator(), Some("or"));
    assert_eq!(sequence_view(&top.operands()[0]).operator(), Some("and"));
}

#[test]
fn not_is_an_operand_of_the_binary_property_operators() {
    for operator in ["and", "or", "implies", "until"] {
        let source = format!("property p; a {operator} not b; endproperty");
        let expr = assertion_expr(&source, PROPERTY_DECL);
        let nodes = expr.node().unwrap().descendants().collect::<Vec<_>>();
        assert!(
            nodes
                .iter()
                .any(|n| n.kind() == PROPERTY_EXPR && n.text().starts_with("not")),
            "`a {operator} not b` has a `not b` operand"
        );
    }
}

#[test]
fn an_assertion_item_may_carry_a_label() {
    let parsed = ok("module m(input clk, a, b);\n\
         must_follow: assert property (@(posedge clk) a |=> b);\n\
         c1: cover property (@(posedge clk) a);\n\
         i1: assert (a);\n\
         endmodule\n");
    let assertion = node(&parsed, CONCURRENT_ASSERTION);
    assert!(assertion.text().starts_with("must_follow: assert"));
    assert!(parsed.syntax().descendant(IMMEDIATE_ASSERTION).is_some());
}

#[test]
fn a_constructor_may_be_declared_outside_its_class() {
    let parsed = ok("class C; extern function new(); endclass\nfunction C::new(); endfunction\n");
    assert!(dump(&parsed.syntax()).contains("FUNCTION_DECL"));
}

#[test]
fn a_class_field_may_be_a_virtual_interface() {
    ok(
        "interface bus; modport rd(input a); logic a; endinterface\n\
        class C;\n  virtual interface bus vif;\n  virtual bus.rd vif2;\n\
        virtual bus vif3;\n  virtual function void f(); endfunction\nendclass\n",
    );
    for prefix in ["virtual interface", "virtual"] {
        for name in ["$unit::bus", "pkg::bus"] {
            let source =
                format!("interface bus; endinterface\nclass C; {prefix} {name} vif; endclass");
            assert!(!parse_systemverilog(&source).is_ok(), "{prefix} {name}");
        }
    }
}

#[test]
fn a_sequence_repetition_and_a_cycle_delay_are_read_by_the_view() {
    // `[+]` and `##[+]` are one or more.
    ok(
        "module m(input clk, a, b); property p; a[+] |=> b; endproperty\n\
        sequence s; a ##[+] b; endsequence endmodule\n",
    );
    // The repetition is part of its operand.
    let repeated = sequence_view(&assertion_expr(
        "sequence s; a[*2]; endsequence",
        SEQUENCE_DECL,
    ));
    assert_eq!(repeated.operands()[0].text(), "a");
    let repetition = repeated.repetition().expect("a repetition");
    assert_eq!(repetition.kind(), Some("*"));
    assert_eq!(repetition.count().unwrap().text(), "2");
    let plus = sequence_view(&assertion_expr(
        "sequence s; a[+]; endsequence",
        SEQUENCE_DECL,
    ));
    let plus = plus.repetition().unwrap();
    assert_eq!(plus.kind(), Some("+"));
    assert!(plus.is_one_or_more());
    // A delay joining two operands is the `##` operator.
    let delayed = sequence_view(&assertion_expr(
        "sequence s; a ##1 a; endsequence",
        SEQUENCE_DECL,
    ));
    assert_eq!(delayed.operator(), Some("##"));
    assert_eq!(delayed.cycle_delay().unwrap().count().unwrap().text(), "1");
    let open = sequence_view(&assertion_expr(
        "sequence s; a ##[+] b; endsequence",
        SEQUENCE_DECL,
    ));
    assert!(open.cycle_delay().unwrap().is_unbounded());
}

#[test]
fn an_omitted_end_label_is_not_the_declared_name() {
    let parsed = ok("class C; endclass\nclass D; endclass : D\n");
    let labels: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::ClassDecl::cast)
        .map(|class| class.end_label().map(str::to_owned))
        .collect();
    assert_eq!(labels, [None, Some("D".to_owned())]);

    // The labels of the unnamed clocking blocks are reported, and are kept
    // in the tree all the same.
    let parsed = parse_systemverilog(
        "module m(input clk, a, b);\n\
         sequence s; a; endsequence\n sequence s2; a; endsequence : s2\n\
         property p; a; endproperty\n property p2; a; endproperty : p2\n\
         clocking cb @(posedge clk); endclocking\n\
         clocking cb2 @(posedge clk); endclocking : cb2\n\
         default clocking @(posedge clk); endclocking : trailing\n\
         global clocking @(posedge clk); endclocking : trailing\n\
         covergroup g @(posedge clk); endgroup\n\
         covergroup g2 @(posedge clk); endgroup : g2\n\
         endmodule\n",
    );
    assert_eq!(
        parsed.render("m.sv"),
        "m.sv:8:48: error: a closing label requires a named clocking block\n\
         m.sv:9:47: error: a closing label requires a named clocking block\n"
    );
    let sequences: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::SequenceDecl::cast)
        .map(|d| d.end_label().map(str::to_owned))
        .collect();
    assert_eq!(sequences, [None, Some("s2".to_owned())]);
    let properties: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::PropertyDecl::cast)
        .map(|d| d.end_label().map(str::to_owned))
        .collect();
    assert_eq!(properties, [None, Some("p2".to_owned())]);
    let clocking: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::ClockingDecl::cast)
        .map(|d| {
            (
                d.name().map(str::to_owned),
                d.end_label().map(str::to_owned),
            )
        })
        .collect();
    assert_eq!(
        clocking,
        [
            (Some("cb".to_owned()), None),
            (Some("cb2".to_owned()), Some("cb2".to_owned())),
            (None, Some("trailing".to_owned())),
            (None, Some("trailing".to_owned())),
        ]
    );
    let groups: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::CovergroupDecl::cast)
        .map(|d| d.end_label().map(str::to_owned))
        .collect();
    assert_eq!(groups, [None, Some("g2".to_owned())]);
}

/// The label after a closing keyword is one identifier (A.1.2, A.1.5,
/// A.2.6, A.2.7, A.2.10, A.2.11, A.4.2, A.5.1). A scoped name is reported
/// at its `::` and a keyword where the name belongs. An escaped identifier
/// spells either as a name. Only a constructor ends in `: new` (A.1.9).
#[test]
fn a_closing_label_is_one_identifier() {
    for (opening, closing) in [
        ("module NAME;", "endmodule"),
        ("interface NAME;", "endinterface"),
        ("program NAME;", "endprogram"),
        ("package NAME;", "endpackage"),
        ("class NAME;", "endclass"),
        ("checker NAME;", "endchecker"),
        (
            "primitive NAME(output o, input i); table 0 : 1; 1 : 0; endtable",
            "endprimitive",
        ),
        ("config NAME; design m;", "endconfig"),
        ("module m; function void NAME();", "endfunction"),
        ("module m; task NAME();", "endtask"),
        ("module m; if (1) begin : NAME", "end"),
        ("module m; sequence NAME; 1;", "endsequence"),
        ("module m; property NAME; 1;", "endproperty"),
        ("module m; covergroup NAME;", "endgroup"),
        (
            "module m(input c); clocking NAME @(posedge c);",
            "endclocking",
        ),
    ] {
        let tail = if opening.starts_with("module m") {
            "endmodule\n"
        } else {
            ""
        };
        let source = |name: &str, label: &str| {
            let opening = opening.replace("NAME", name);
            format!("{opening}\n{closing} : {label}\n{tail}")
        };
        for name in ["a", "\\new ", "\\a::b "] {
            ok(&source(name, name));
        }

        let scoped = source("a", "a::b");
        let parsed = parse_systemverilog(&scoped);
        let at = format!("m.sv:2:{}: error: expected a ", closing.len() + 5);
        let rendered = parsed.render("m.sv");
        assert!(rendered.starts_with(&at), "{scoped}{rendered}");
        assert!(rendered.contains("found `::`"), "{scoped}{rendered}");
        assert_eq!(parsed.syntax().text(), scoped);

        if closing != "endfunction" {
            let keyword = source("\\new ", "new");
            let parsed = parse_systemverilog(&keyword);
            let at = format!("m.sv:2:{}: error: expected a name\n", closing.len() + 4);
            assert_eq!(parsed.render("m.sv"), at, "{keyword}");
            assert_eq!(parsed.syntax().text(), keyword);
        }
    }
    ok("class c; function new(); endfunction : new endclass");
    ok("class c; extern function new(); endclass function c::new(); endfunction : new");
}

#[test]
fn deeply_nested_sequence_prefixes_are_reported_not_a_crash() {
    let delays = "##1 ".repeat(5000);
    let clocks = "@(posedge clk) ".repeat(5000);
    for prefix in [delays, clocks, "first_match(".repeat(5000)] {
        let source =
            format!("module m(input clk, a); sequence s; {prefix}a; endsequence endmodule\n");
        let parsed = parse_systemverilog(&source);
        assert!(!parsed.is_ok());
    }
}

#[test]
fn a_clocking_block_holds_assertion_item_declarations() {
    let parsed = ok("module m(input clk, a, b);\n\
         clocking cb @(posedge clk);\n  property p; a |=> b; endproperty\n\
         sequence s; a ##1 b; endsequence\n  assert property (p);\nendclocking\n\
         endmodule\n");
    let clocking = node(&parsed, CLOCKING_DECL);
    for kind in [PROPERTY_DECL, SEQUENCE_DECL, CONCURRENT_ASSERTION] {
        assert!(
            clocking
                .children()
                .filter(|item| item.kind() == CLOCKING_ITEM)
                .any(|item| item.children().any(|child| child.kind() == kind)),
            "{kind:?} is a clocking item"
        );
    }
}

#[test]
fn parameter_kind_is_local_to_each_header_list() {
    let parsed = ok(concat!(
        "typedef int t;\n",
        "module first #(parameter type T = int)(); endmodule\n",
        "module second #(N = 4)(); endmodule\n",
        "module mixed #(type T = int, U = t, t N = 4)(); endmodule\n",
        "module generic #(type T, U)(); T a; U b; endmodule\n",
        "class C #(type T); T item; endclass\n",
    ));
    let headers: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::ModuleDecl::cast)
        .map(|module| module.header().unwrap().params().unwrap())
        .collect();
    let second = headers[1].assignments().next().unwrap();
    assert_eq!(second.name(), Some("N"));
    assert_eq!(second.value().unwrap().text(), "4");
    let mixed: Vec<_> = headers[2].assignments().collect();
    assert_eq!(mixed.len(), 3);
    assert_eq!(mixed[1].name(), Some("U"));
    assert_eq!(mixed[1].value().unwrap().text(), "t");
    assert_eq!(mixed[2].name(), Some("N"));
    assert_eq!(mixed[2].value().unwrap().text(), "4");

    assert!(headers[3].is_type());
    let class = ast::ClassDecl::cast(node(&parsed, CLASS_DECL)).unwrap();
    let class_params = class.parameters().unwrap();
    assert!(class_params.is_type());
    for (parameters, names) in [(&headers[3], &["T", "U"][..]), (&class_params, &["T"][..])] {
        let assignments: Vec<_> = parameters.assignments().collect();
        assert_eq!(assignments.len(), names.len());
        for (assignment, name) in assignments.iter().zip(names) {
            assert_eq!(assignment.name(), Some(*name));
            assert!(assignment.value().is_none());
        }
    }

    let body = parse_systemverilog("module m; parameter type T; endmodule");
    assert!(body.render("test.sv").contains("expected `=`"));
}

#[test]
fn property_prefixes_bind_as_operands_on_either_side() {
    let expr = assertion_expr("property p; not (a and b); endproperty", PROPERTY_DECL);
    let Expr::Node(ExprKind::Property(property)) = expr else {
        panic!("expected the enclosing not");
    };
    assert_eq!(property.operator(), Some("not"));
    assert_eq!(property.operands()[0].text(), "(a and b)");

    for operator in [
        "and",
        "or",
        "implies",
        "iff",
        "until",
        "s_until",
        "until_with",
        "s_until_with",
    ] {
        for (body, expected) in [
            (format!("not a {operator} b"), ["not a", "b"]),
            (format!("a {operator} not b"), ["a", "not b"]),
            (format!("a {operator} always b"), ["a", "always b"]),
        ] {
            let source = format!("property p; {body}; endproperty");
            let expression = assertion_expr(&source, PROPERTY_DECL);
            let (actual_operator, operands) = match expression {
                Expr::Node(ExprKind::Property(node)) => {
                    (node.operator().map(str::to_owned), node.operands())
                }
                Expr::Node(ExprKind::Sequence(node)) => {
                    (node.operator().map(str::to_owned), node.operands())
                }
                other => panic!("expected a binary operator in {}", other.text()),
            };
            assert_eq!(actual_operator.as_deref(), Some(operator), "{body}");
            assert_eq!(
                operands.iter().map(Expr::text).collect::<Vec<_>>(),
                expected,
                "{body}"
            );
            for operand in operands {
                let Some((prefix, value)) = operand.text().split_once(' ') else {
                    continue;
                };
                let Expr::Node(ExprKind::Property(node)) = &operand else {
                    panic!("expected a prefix property in {body}");
                };
                assert_eq!(node.operator(), Some(prefix));
                assert!(node.is_prefix());
                assert_eq!(
                    node.operands().iter().map(Expr::text).collect::<Vec<_>>(),
                    [value]
                );
            }
        }
    }
}

#[test]
fn a_default_clocking_reference_ends_at_its_semicolon() {
    let parsed = ok(concat!(
        "module m(input clk, a);\n",
        "  clocking cb @(posedge clk); input a; endclocking\n",
        "  default clocking cb;\n",
        "  property p; a; endproperty\n",
        "  assert property (a);\n",
        "endmodule\n",
    ));
    let items = items(&parsed);
    let [Item::Clocking(block), Item::Clocking(reference), Item::Property(_), Item::Assertion(_)] =
        items.as_slice()
    else {
        panic!("expected a clocking block, reference, property and assertion as siblings");
    };
    assert!(block.event().is_some());
    assert_eq!(block.items().count(), 1);
    assert!(reference.is_default());
    assert!(reference.is_default_reference());
    assert_eq!(reference.name(), Some("cb"));
    assert_eq!(reference.text(), "default clocking cb;");
    assert!(reference.event().is_none());
    assert_eq!(reference.items().count(), 0);

    let unclosed = parse_systemverilog(
        "module m(input clk, a); clocking cb @(posedge clk); input a; endmodule",
    );
    assert!(unclosed
        .render("test.sv")
        .contains("expected `endclocking`"));
    let module = ast::ModuleDecl::cast(node(&unclosed, MODULE_DECL)).unwrap();
    assert!(module.syntax().text().ends_with("endmodule"));
}

#[test]
fn assertion_ports_keep_local_directions_and_declaration_boundaries() {
    let parsed = ok(concat!(
        "module m(input logic a, b);\n",
        "  typedef int word_t;\n",
        "  sequence s((* keep *) local word_t z[2], local input int i = 1,\n",
        "             local output int o, local inout int io, untyped extra);\n",
        "    (a, o = i) ##1 b;\n",
        "  endsequence : s\n",
        "  property p(local int z, local input int i);\n",
        "    a |-> b;\n",
        "  endproperty : p\n",
        "  int after;\n",
        "endmodule\n",
    ));
    let items = items(&parsed);
    let [_, Item::Sequence(sequence), Item::Property(property), after] = items.as_slice() else {
        panic!("expected the typedef, sequence, property and following declaration");
    };
    assert_eq!(sequence.end_label(), Some("s"));
    assert_eq!(
        sequence.spec().unwrap().expression().unwrap().text(),
        "(a, o = i) ##1 b"
    );
    assert_eq!(property.end_label(), Some("p"));
    assert_eq!(
        property.spec().unwrap().expression().unwrap().text(),
        "a |-> b"
    );
    assert_eq!(after.syntax().text(), "int after;");

    for (list, expected) in [
        (
            sequence.ports().unwrap(),
            &[
                ("z", None, true, "(* keep *) local word_t z[2]"),
                ("i", Some("input"), true, "local input int i = 1"),
                ("o", Some("output"), true, "local output int o"),
                ("io", Some("inout"), true, "local inout int io"),
                ("extra", None, false, "untyped extra"),
            ][..],
        ),
        (
            property.ports().unwrap(),
            &[
                ("z", None, true, "local int z"),
                ("i", Some("input"), true, "local input int i"),
            ][..],
        ),
    ] {
        let ports: Vec<_> = list.ports().collect();
        assert_eq!(ports.len(), expected.len());
        for (port, (name, direction, local, text)) in ports.iter().zip(expected) {
            assert_eq!(port.name(), Some(*name));
            assert_eq!(port.direction(), *direction);
            assert_eq!(port.is_local(), *local);
            assert_eq!(port.text(), *text);
        }
    }
}

#[test]
fn clocking_drives_keep_the_cycle_delay_and_right_hand_side() {
    let parsed = ok(concat!(
        "`define CYCLES 1\n",
        "module m(input logic clk, a);\n",
        "  parameter int n = 2;\n",
        "  logic b;\n",
        "  default clocking cb @(posedge clk); output b; endclocking\n",
        "  initial begin\n",
        "    cb.b <= ##2 1'b1;\n",
        "    cb.b <= ##n (a ^ b);\n",
        "    cb.b <= ##(n + 1) a;\n",
        "    ##1 cb.b <= 1'b0;\n",
        "    ##`CYCLES cb.b <= a;\n",
        "    b <= #1 a;\n",
        "  end\n",
        "endmodule\n",
    ));
    let statements = initial_statements(&parsed);
    assert_eq!(statements.len(), 6);

    for (stmt, (count, value)) in
        statements
            .iter()
            .zip([("2", "1'b1"), ("n", "(a ^ b)"), ("(n + 1)", "a")])
    {
        let StmtKind::Nonblocking(drive) = stmt.kind() else {
            panic!("expected a clocking drive in {}", stmt.text());
        };
        assert_eq!(drive.lvalue().unwrap().text(), "cb.b");
        let delay = ast::CycleDelay::cast(drive.control().unwrap()).unwrap();
        assert_eq!(delay.count().unwrap().text(), count);
        assert_eq!(drive.value().unwrap().text(), value);
    }

    let StmtKind::Cycle(delay, Some(body)) = statements[3].kind() else {
        panic!("expected a cycle delay before the drive");
    };
    assert_eq!(delay.count().unwrap().text(), "1");
    let StmtKind::Nonblocking(drive) = body.kind() else {
        panic!("expected the delayed statement to drive cb.b");
    };
    assert_eq!(drive.lvalue().unwrap().text(), "cb.b");
    assert!(drive.control().is_none());
    assert_eq!(drive.value().unwrap().text(), "1'b0");

    let StmtKind::Cycle(delay, Some(_)) = statements[4].kind() else {
        panic!("expected a macro as the delay count");
    };
    assert_eq!(delay.count().unwrap().text(), "`CYCLES");

    let StmtKind::Nonblocking(assign) = statements[5].kind() else {
        panic!("expected a nonblocking assignment");
    };
    assert_eq!(assign.control().unwrap().kind(), DELAY_CONTROL);
    assert_eq!(assign.value().unwrap().text(), "a");
}

#[test]
fn delayed_assertions_expose_the_operator_and_its_operands() {
    for operator in ["|->", "|=>", "#-#", "#=#"] {
        let source = format!("property p; a {operator} b; endproperty");
        let Expr::Node(ExprKind::Property(property)) = assertion_expr(&source, PROPERTY_DECL)
        else {
            panic!("expected a property operator in {source}");
        };
        assert_eq!(property.operator(), Some(operator));
        assert!(!property.is_prefix());
        assert_eq!(
            property
                .operands()
                .iter()
                .map(Expr::text)
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    for (body, expected) in [("a ##1 b", &["a", "b"][..]), ("##1 b", &["b"][..])] {
        let source = format!("sequence s; {body}; endsequence");
        let sequence = sequence_view(&assertion_expr(&source, SEQUENCE_DECL));
        assert_eq!(sequence.operator(), Some("##"));
        assert_eq!(sequence.cycle_delay().unwrap().text(), "##1");
        assert_eq!(
            sequence
                .operands()
                .iter()
                .map(Expr::text)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn sequence_match_items_include_calls_assignments_and_increments() {
    for form in ["", "first_match"] {
        let parsed = ok(&format!(
            concat!(
                "module m(input clk, a);\n",
                "  function void f(); endfunction\n",
                "  sequence s; {form}(a, f(), x = 1, x += 2, ++x, y--, f); endsequence\n",
                "  assert property (@(posedge clk) s);\n",
                "endmodule\n",
            ),
            form = form
        ));
        let sequence = ast::SequenceDecl::cast(node(&parsed, SEQUENCE_DECL)).unwrap();
        let expression = sequence.spec().unwrap().expression().unwrap();
        let match_items: Vec<_> = match expression {
            Expr::Node(ExprKind::Paren(paren)) => {
                assert_eq!(paren.inner().unwrap().text(), "a");
                paren.sequence_match_items().collect()
            }
            Expr::Node(ExprKind::FirstMatch(first)) => {
                assert_eq!(first.sequence().unwrap().text(), "a");
                assert_eq!(first.match_items().count(), 2);
                first.sequence_match_items().collect()
            }
            other => panic!("expected a sequence with match items in {}", other.text()),
        };
        let [ast::SequenceMatchItem::Call(call), ast::SequenceMatchItem::Assignment(assignment), ast::SequenceMatchItem::Assignment(compound), ast::SequenceMatchItem::Prefix(prefix), ast::SequenceMatchItem::Postfix(postfix), ast::SequenceMatchItem::Call(bare_call)] =
            match_items.as_slice()
        else {
            panic!("unexpected match items: {match_items:?}");
        };
        assert_eq!(call.text(), "f()");
        assert_eq!(assignment.lvalue().unwrap().text(), "x");
        assert_eq!(assignment.value().unwrap().text(), "1");
        assert_eq!(compound.text(), "x += 2");
        assert_eq!(prefix.text(), "++x");
        assert_eq!(postfix.text(), "y--");
        assert_eq!(bare_call.text(), "f");
    }
}

#[test]
fn class_members_keep_visibility_after_other_members() {
    let parsed =
        ok("class C; int x; local int hidden; protected function void f(); endfunction endclass");
    assert!(parsed.syntax().descendant(ERROR).is_none());
    let class = ast::ClassDecl::cast(node(&parsed, CLASS_DECL)).unwrap();
    let members: Vec<_> = class.items().map(|item| item.kind()).collect();
    let [ast::ClassItemKind::Property(public), ast::ClassItemKind::Property(hidden), ast::ClassItemKind::Method(method)] =
        members.as_slice()
    else {
        panic!("unexpected class members: {members:?}");
    };
    assert_eq!(public.names()[0].name(), Some("x"));
    assert_eq!(hidden.names()[0].name(), Some("hidden"));
    assert!(hidden
        .syntax()
        .descendant_tokens()
        .any(|token| token.kind() == KW_local));
    assert_eq!(method.visibility(), Some("protected"));
}

#[test]
fn class_recovery_counts_significant_tokens() {
    let source = "class C;   endmodule endclass module next; endmodule";
    let parsed = parse_systemverilog(source);
    assert_eq!(parsed.syntax().text(), source);
    assert_eq!(
        parsed.diagnostics().len(),
        1,
        "{}",
        parsed.render("test.sv")
    );
    assert_eq!(
        ast::ModuleDecl::cast(node(&parsed, MODULE_DECL))
            .unwrap()
            .name(),
        Some("next")
    );
}

#[test]
fn property_cases_keep_property_operands() {
    let source = "property p; case (c) 1: a |=> b; default: b; endcase endproperty";
    let Expr::Node(ExprKind::PropertyConditional(case)) = assertion_expr(source, PROPERTY_DECL)
    else {
        panic!("expected a property case");
    };
    let case = ast::PropertyCase::cast(case).unwrap();
    let arms: Vec<_> = case.items().collect();
    assert_eq!(arms.len(), 2);
    let implication = ast::PropertyExpr::cast(arms[0].child_node(PROPERTY_EXPR).unwrap()).unwrap();
    assert_eq!(implication.operator(), Some("|=>"));
    assert_eq!(
        implication
            .operands()
            .iter()
            .map(Expr::text)
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(arms[1].kind(), CASE_DEFAULT);
}

#[test]
fn sequence_operands_exclude_property_operators() {
    for body in ["not a", "a and always b", "(a |=> b)", "(a ##1 (not b))"] {
        let source = format!("sequence s; {body}; endsequence");
        let parsed = parse_systemverilog(&source);
        assert_eq!(parsed.syntax().text(), source);
        assert!(!parsed.is_ok(), "accepted a property operator in {source}");
    }
    let expr = assertion_expr("sequence s; (a ##1 b) and c; endsequence", SEQUENCE_DECL);
    assert_eq!(sequence_view(&expr).operator(), Some("and"));
    let expr = assertion_expr("property p; (a |=> b); endproperty", PROPERTY_DECL);
    let Expr::Node(ExprKind::Paren(paren)) = expr else {
        panic!("expected a parenthesized property");
    };
    assert_eq!(paren.inner().unwrap().kind(), PROPERTY_EXPR);
}

#[test]
fn implication_antecedents_must_be_sequences() {
    let property = |antecedent: &str| {
        format!(
            "module m(input clk, a, b);\n\
             property p; @(posedge clk) {antecedent} |-> b; endproperty\n\
             endmodule"
        )
    };
    for antecedent in ["not a", "(not a)", "strong(a)"] {
        let parsed = parse_systemverilog(&property(antecedent));
        let [diagnostic] = parsed.diagnostics() else {
            panic!(
                "expected one diagnostic for `{antecedent}`\n{}",
                parsed.render("test.sv")
            );
        };
        assert_eq!(
            diagnostic.message, "expected a sequence operand, found a property",
            "antecedent: {antecedent}"
        );
    }
    for antecedent in ["a and b", "(a ##1 b)"] {
        ok(&property(antecedent));
    }
}

#[test]
fn type_arguments_and_parameterized_scopes() {
    let parsed = ok(concat!(
        "package p; class Base; endclass endpackage\n",
        "class Box #(type T = int); typedef T value_t; endclass\n",
        "class Child extends p::Base; endclass\n",
        "interface bus #(parameter int W = 1); logic [W-1:0] data; modport rd(input data); endinterface\n",
        "module m;\n",
        "  Box#(.T(int)) named_arg;\n",
        "  Box#(logic [7:0]) packed_arg;\n",
        "  Box#(int)::value_t scoped;\n",
        "  virtual bus#(4).rd vif;\n",
        "endmodule\n",
    ));
    let items = items(&parsed);
    let [Item::Var(named), Item::Var(packed), Item::Var(scoped), Item::Var(vif)] = items.as_slice()
    else {
        panic!("unexpected items: {items:?}");
    };
    for (decl, argument) in [(named, "int"), (packed, "logic [7:0]"), (scoped, "int")] {
        let ty = decl.data_type().unwrap().class_type().unwrap();
        let argument_node = ty.syntax().descendant(DATA_TYPE).unwrap();
        assert_eq!(argument_node.text(), argument);
    }
    let scoped = scoped.data_type().unwrap().class_type().unwrap();
    assert_eq!(scoped.name(), Some("value_t"));
    assert_eq!(
        scoped.path().unwrap().segments().collect::<Vec<_>>(),
        ["Box", "value_t"]
    );
    let vif = vif.data_type().unwrap().class_type().unwrap();
    assert_eq!(vif.name(), Some("bus"));
    assert_eq!(vif.parameters().unwrap().text(), "#(4)");
    assert_eq!(vif.modport(), Some("rd"));

    let child = parsed
        .syntax()
        .descendants()
        .filter_map(ast::ClassDecl::cast)
        .find(|class| class.name() == Some("Child"))
        .unwrap();
    let base = child.extends().next().unwrap();
    assert_eq!(base.name(), Some("Base"));
    assert_eq!(base.path().unwrap().text(), "p::Base");
}

#[test]
fn parameter_arguments_can_be_specialized_class_types() {
    let parsed = ok(concat!(
        "class C #(type T = int); endclass\n",
        "class D #(type T = int); localparam int N = 2; endclass\n",
        "package pk; class E #(type T = int); endclass endpackage\n",
        "module m;\n",
        "  C #(D#(int)) a;\n",
        "  C #(pk::E#(bit)) b;\n",
        "  C #(.T(pk::E#(bit))) c;\n",
        "  C #(pk::E) d;\n",
        "  other #(D#(int)::N + 1) u();\n",
        "endmodule\n",
    ));
    let items = items(&parsed);
    for (item, path, parameters) in [
        (&items[0], "D", "#(int)"),
        (&items[1], "pk::E", "#(bit)"),
        (&items[2], "pk::E", "#(bit)"),
    ] {
        let Item::Var(decl) = item else {
            panic!("expected a variable declaration");
        };
        let outer = decl.data_type().unwrap().class_type().unwrap();
        let argument = outer.parameters().unwrap().descendant(DATA_TYPE).unwrap();
        let inner = ast::DataType::cast(argument).unwrap().class_type().unwrap();
        assert_eq!(inner.path().unwrap().text(), path);
        assert_eq!(inner.parameters().unwrap().text(), parameters);
    }
    let Item::Var(plain) = &items[3] else {
        panic!("expected a variable declaration");
    };
    let plain = plain.data_type().unwrap().class_type().unwrap();
    let params = plain.parameters().unwrap();
    assert_eq!(params.descendant(PATH_EXPR).unwrap().text(), "pk::E");
    let expression = node(&parsed, BINARY_EXPR);
    assert_eq!(expression.text(), "D#(int)::N + 1");
}

#[test]
fn coverpoints_keep_the_type_separate_from_the_label() {
    let parsed = ok(concat!(
        "package pk; typedef logic [7:0] sample_t; endpackage\n",
        "module m(input int a);\n",
        "  covergroup cg;\n",
        "    pa: coverpoint a;\n",
        "    int pb: coverpoint a;\n",
        "    pk::sample_t pc: coverpoint a;\n",
        "    signed [7:0] pd: coverpoint a;\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    let group = ast::CovergroupDecl::cast(node(&parsed, COVERGROUP_DECL)).unwrap();
    let points: Vec<_> = group.coverpoints().collect();
    assert_eq!(points.len(), 4);
    for (point, (label, ty)) in points.iter().zip([
        ("pa", None),
        ("pb", Some("int")),
        ("pc", Some("pk::sample_t")),
        ("pd", Some("signed [7:0]")),
    ]) {
        assert_eq!(point.label(), Some(label));
        let data_type = point.data_type();
        assert_eq!(data_type.as_ref().map(AstNode::text), ty);
        assert_eq!(point.expression().unwrap().text(), "a");
    }
}

#[test]
fn a_cross_bin_filter_follows_the_intersect_range_list() {
    let source = |selection: &str| {
        format!(
            "module m(input int a, b); covergroup cg; ca: coverpoint a; cb: coverpoint b; \
             cross ca, cb {{ bins sel = {selection}; }} endgroup endmodule"
        )
    };
    for selection in [
        "binsof(ca) with (ca < 2)",
        "binsof(ca) intersect {1} with (ca < 2)",
        "binsof(ca) intersect {1} with (ca < 2) matches 1",
        "binsof(ca) intersect {1} && binsof(cb) with (ca < 2)",
    ] {
        let parsed = ok(&source(selection));
        let group = ast::CovergroupDecl::cast(node(&parsed, COVERGROUP_DECL)).unwrap();
        let cross = group.crosses().next().unwrap();
        let bin = cross.bins().next().unwrap();
        assert_eq!(bin.name(), Some("sel"));
        let expression = bin.syntax().child_node(EXPR).unwrap();
        assert_eq!(expression.text(), selection);
        assert_eq!(expression.descendant(BINARY_EXPR).unwrap().text(), "ca < 2");
    }
    let inverted = source("binsof(ca) with (ca < 2) intersect {1}");
    let parsed = parse_systemverilog(&inverted);
    assert_eq!(parsed.syntax().text(), inverted);
    assert_eq!(
        parsed.diagnostics()[0].message,
        "expected `;`, found `intersect`"
    );
}

#[test]
fn a_coverpoint_bin_reads_its_size_filter_guard_and_transition_list() {
    for bin in [
        "bins mid[4] = {[4:7]};",
        "bins mid[n + 1] = {[4:7]};",
        "bins all[] = {[0:7]};",
        "bins filt[] = {[0:9]} with (item % 3 == 0);",
        "bins iffd = {11} iff (a);",
        "bins filt = {[0:9]} with (item % 3 == 0) iff (a);",
        "bins tl[] = (1 => 2), (3 => 4);",
        "bins tl = (1 => 2), (3 => 4 [*2]) iff (a);",
        "bins trr = (1 => 2 [*3] => 4);",
        "bins hi = cp with (item > 3) iff (a);",
        "bins other = default iff (a);",
        "ignore_bins ig[2] = {1, 2};",
    ] {
        let source = format!(
            "module m(input int a, n); covergroup cg; cp: coverpoint a {{ {bin} }} endgroup \
             int after; endmodule"
        );
        let parsed = ok(&source);
        assert_eq!(node(&parsed, BINS_DECL).text(), bin, "{bin}");
    }
    // The old reading, a second bracket group after `[]`, is not a bin.
    let source = "module m(input int a); covergroup cg; cp: coverpoint a { bins b[] [4] = {1}; } \
                  endgroup endmodule";
    let parsed = parse_systemverilog(source);
    assert_eq!(parsed.syntax().text(), source);
    assert!(!parsed.diagnostics().is_empty());
}

#[test]
fn a_labeled_coverage_cross_keeps_its_coverpoints() {
    let parsed = ok(concat!(
        "module m(input bit a, b);\n",
        "  covergroup cg;\n",
        "    pa: coverpoint a;\n",
        "    pb: coverpoint b;\n",
        "    ab: cross pa, pb;\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    let group = ast::CovergroupDecl::cast(node(&parsed, COVERGROUP_DECL)).unwrap();
    assert_eq!(
        group
            .coverpoints()
            .map(|point| point.label().unwrap().to_owned())
            .collect::<Vec<_>>(),
        ["pa", "pb"]
    );
    let crosses: Vec<_> = group.crosses().collect();
    assert_eq!(crosses.len(), 1);
    assert_eq!(crosses[0].label(), Some("ab"));
    assert_eq!(crosses[0].identifiers(), ["pa", "pb"]);
}

#[test]
fn inline_randomization_constraints_accept_multiple_identifiers() {
    let parsed = ok(concat!(
        "class C;\n",
        "  rand int x, y;\n",
        "  function bit f(); return this.randomize() with (x, y) { x < y; }; endfunction\n",
        "endclass\n",
        "module m;\n",
        "  int values[], result[$];\n",
        "  initial result = values.find() with (item > 0);\n",
        "endmodule\n",
    ));
    let clauses: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == WITH_CLAUSE)
        .collect();
    assert_eq!(clauses.len(), 2);
    assert_eq!(
        clauses[0]
            .child_nodes(NAME)
            .map(|name| name.text().to_owned())
            .collect::<Vec<_>>(),
        ["x", "y"]
    );
    assert_eq!(
        clauses[0].child_node(CONSTRAINT_BLOCK).unwrap().text(),
        "{ x < y; }"
    );
    assert_eq!(clauses[1].text(), "with (item > 0)");
    assert_eq!(
        clauses[1].descendant(BINARY_EXPR).unwrap().text(),
        "item > 0"
    );
}

#[test]
fn default_disable_and_assertion_are_sibling_module_items() {
    let parsed = ok(concat!(
        "module m(input clk, rst, a, b);\n",
        "  default clocking cb @(posedge clk); endclocking\n",
        "  default disable iff (rst);\n",
        "  assert property (a |=> b);\n",
        "endmodule\n",
    ));
    let items = items(&parsed);
    let [Item::Clocking(clocking), Item::DefaultDisable(disable), Item::Assertion(assertion)] =
        items.as_slice()
    else {
        panic!("unexpected items: {items:?}");
    };
    assert!(clocking.is_default());
    assert_eq!(disable.syntax().text(), "default disable iff (rst);");
    assert_eq!(disable.condition().unwrap().text(), "rst");
    assert_eq!(assertion.text(), "assert property (a |=> b);");
}

#[test]
fn assertion_locals_read_the_whole_type() {
    for ty in [
        "logic [3:0]",
        "int unsigned",
        "pkg::word_t",
        "var logic [3:0]",
    ] {
        for (keyword, end, body) in [
            (
                "property",
                "endproperty",
                "(a, saved = data) |=> (data == saved)",
            ),
            (
                "sequence",
                "endsequence",
                "(a, saved = data) ##1 (data == saved)",
            ),
        ] {
            let source = format!(
                "module m(input clk, a, input [3:0] data);\n  {keyword} p; {ty} saved; {body}; {end}\n  wire after;\nendmodule\n"
            );
            let parsed = ok(&source);
            let items = items(&parsed);
            let [first, Item::Net(_)] = items.as_slice() else {
                panic!("the next item is not a sibling in {source}: {items:?}");
            };
            match first {
                Item::Property(p) => {
                    assert_eq!(p.variables().count(), 1, "{source}");
                    assert_eq!(p.variables().next().unwrap().text(), format!("{ty} saved;"));
                    assert_eq!(p.spec().unwrap().expression().unwrap().text(), body);
                }
                Item::Sequence(s) => {
                    assert_eq!(s.variables().count(), 1, "{source}");
                    assert_eq!(s.variables().next().unwrap().text(), format!("{ty} saved;"));
                    assert_eq!(s.spec().unwrap().expression().unwrap().text(), body);
                }
                other => panic!("unexpected item {other:?}"),
            }
        }
    }
}

#[test]
fn assertion_port_defaults_use_the_assertion_grammar() {
    for (source, default) in [
        ("property chk(v = a |-> b); v; endproperty", "v = a |-> b"),
        ("sequence chk(v = a ##1 b); v; endsequence", "v = a ##1 b"),
        (
            "property chk(x, v = a |=> b, y); v; endproperty",
            "v = a |=> b",
        ),
    ] {
        let source = format!("module m(input a, b);\n  {source}\n  wire after;\nendmodule\n");
        let parsed = ok(&source);
        let items = items(&parsed);
        let [first, Item::Net(_)] = items.as_slice() else {
            panic!("the next item is not a sibling in {source}: {items:?}");
        };
        let ports = match first {
            Item::Property(p) => p.ports(),
            Item::Sequence(s) => s.ports(),
            other => panic!("unexpected item {other:?}"),
        }
        .unwrap();
        let texts: Vec<String> = ports
            .syntax()
            .children()
            .map(|port| port.text().to_string())
            .collect();
        assert!(
            texts.iter().any(|t| t == default),
            "{texts:?} lacks {default}"
        );
    }
}

#[test]
fn strength_operators_take_a_sequence_operand() {
    for operator in ["strong", "weak"] {
        for operand in ["a ##1 b", "a", "a [*2]"] {
            let source = format!("property p; {operator}({operand}); endproperty");
            let expr = assertion_expr(&source, PROPERTY_DECL);
            let Expr::Node(ExprKind::Property(property)) = expr else {
                panic!("not a property operator in {source}");
            };
            assert_eq!(property.operator(), Some(operator), "{source}");
            assert!(property.is_prefix());
            let operands = property.operands();
            assert_eq!(operands.len(), 1, "{source}");
            assert_eq!(operands[0].text(), operand);
        }
        for operand in ["a |-> b", "a |=> b", "not a"] {
            let source = format!("property p; {operator}({operand}); endproperty");
            let parsed = parse_systemverilog(&source);
            assert_eq!(parsed.syntax().text(), source);
            assert!(!parsed.is_ok(), "accepted a property operand in {source}");
        }
    }
}

#[test]
fn scoped_values_start_assertion_bodies() {
    for local in ["", "cfg::word_t saved;"] {
        let parsed = ok(&format!(
            "package cfg; typedef bit word_t; localparam bit ON = 1; endpackage
             module m(input a);
               property p; {local} cfg::ON |-> a; endproperty
               sequence s; {local} cfg::ON ##1 a; endsequence
               wire after;
             endmodule"
        ));
        let items = items(&parsed);
        let [Item::Property(p), Item::Sequence(s), Item::Net(_)] = items.as_slice() else {
            panic!("unexpected module items: {items:?}");
        };
        for (variables, spec, body) in [
            (p.variables().collect::<Vec<_>>(), p.spec(), "cfg::ON |-> a"),
            (s.variables().collect(), s.spec(), "cfg::ON ##1 a"),
        ] {
            assert_eq!(variables.len(), usize::from(!local.is_empty()));
            if let Some(variable) = variables.first() {
                assert_eq!(variable.text(), local);
            }
            assert_eq!(spec.unwrap().expression().unwrap().text(), body);
        }
    }
}

#[test]
fn strength_keywords_are_reserved_in_sequences() {
    for op in ["strong", "weak"] {
        for decl in [
            format!("sequence s; {op}(a ##1 b); endsequence"),
            format!("property p; {op}({op}(a)); endproperty"),
            format!("property p; {op}(a ##1 ({op}(b))); endproperty"),
            format!("property p; a ##1 ({op}(b)); endproperty"),
            format!("property p; ({op}(a)) ##1 b; endproperty"),
            format!("property p; {op}(a) |-> b; endproperty"),
            format!("property p; a throughout ({op}(b)); endproperty"),
            format!("property p; ({op}(a))[*2]; endproperty"),
        ] {
            let source = format!("module m(input a, b); {decl} endmodule");
            let parsed = parse_systemverilog(&source);
            assert_eq!(parsed.syntax().text(), source);
            assert!(!parsed.is_ok(), "accepted {decl}");
        }
        let source = format!(r"sequence s; \{op} (a); endsequence");
        assert!(matches!(
            assertion_expr(&source, SEQUENCE_DECL),
            Expr::Node(ExprKind::Call(_))
        ));
    }
}

#[test]
fn assertions_keep_their_distributions() {
    let dist = "a -> b dist {0 := 1, [1:2] :/ 3}";
    for (declaration, parent) in [
        (format!("property p; {dist}; endproperty"), PROPERTY_SPEC),
        (
            format!("sequence s; {dist} ##1 b; endsequence"),
            SEQUENCE_EXPR,
        ),
        (
            format!("property p; {dist} throughout b; endproperty"),
            SEQUENCE_EXPR,
        ),
        (
            format!("property p; disable iff ({dist}) b; endproperty"),
            PROPERTY_SPEC,
        ),
        (
            format!("sequence s; disable iff ({dist}) b; endsequence"),
            PROPERTY_SPEC,
        ),
        (
            format!("cover sequence (disable iff ({dist}) b);"),
            PROPERTY_SPEC,
        ),
        (
            format!("default disable iff ({dist});"),
            DEFAULT_DISABLE_DECL,
        ),
        (
            format!("property p; if ({dist}) b; endproperty"),
            PROPERTY_IF,
        ),
        (
            format!("property p; case ({dist}) 0: b; endcase endproperty"),
            PROPERTY_CASE,
        ),
        (
            format!("property p; case (b) 0, {dist}: b; endcase endproperty"),
            CASE_ITEM,
        ),
        (
            format!("property p; accept_on ({dist}) b; endproperty"),
            PAREN_EXPR,
        ),
    ] {
        let parsed = ok(&format!(
            "module m(input a, b); {declaration} wire after; endmodule"
        ));
        let items = items(&parsed);
        assert!(
            matches!(items.as_slice(), [_, Item::Net(_)]),
            "{declaration}"
        );
        let distribution =
            ast::DistExpr::cast(node(&parsed, parent).child_node(DIST_EXPR).unwrap()).unwrap();
        assert_eq!(distribution.text(), dist);
        assert_eq!(distribution.expression().unwrap().text(), "a -> b");
        assert_eq!(distribution.items().count(), 2);
    }
    for invalid in [
        "disable iff ((a ##1 b)) b",
        "if (a |-> b) b",
        "a dist {0 := (a ##1 b)}",
    ] {
        let source = format!("module m(input a, b); property p; {invalid}; endproperty endmodule");
        assert!(!parse_systemverilog(&source).is_ok(), "{invalid}");
    }
}

#[test]
fn nonblocking_event_triggers_include_their_optional_timing_control() {
    for (control, kind) in [
        ("#2", DELAY_CONTROL),
        ("@(posedge clk)", EVENT_CONTROL),
        ("repeat (2) @(posedge clk)", EVENT_CONTROL),
    ] {
        let statement = format!("->> {control} ready;");
        let parsed = ok(&format!(
            "module m(input clk); event ready; initial {statement} endmodule"
        ));
        let trigger = ast::EventTrigger::cast(node(&parsed, EVENT_TRIGGER)).unwrap();
        assert_eq!(trigger.text(), statement);
        assert!(trigger.is_nonblocking());
        assert_eq!(trigger.syntax().child_node(kind).unwrap().text(), control);
        assert_eq!(trigger.event().unwrap().text(), "ready");

        let blocking =
            format!("module m(input clk); event ready; initial -> {control} ready; endmodule");
        assert!(!parse_systemverilog(&blocking).is_ok(), "{blocking}");
    }
}

#[test]
fn an_event_trigger_names_a_selected_event() {
    let sub = "module sub; event e; endmodule\n";
    for (statement, event, segments) in [
        ("-> e[1];", "e[1]", &["e"][..]),
        ("->> e[1];", "e[1]", &["e"][..]),
        ("->> #2 e[1];", "e[1]", &["e"][..]),
        ("-> e[i];", "e[i]", &["e"][..]),
        ("-> u[1].e;", "u[1].e", &["u", "e"][..]),
        (
            "-> $root.top.u[1].e;",
            "$root.top.u[1].e",
            &["$root", "top", "u", "e"][..],
        ),
    ] {
        let parsed = ok(&format!(
            "{sub}module top;\n  event e[2];\n  int i;\n  sub u[2] ();\n  initial {statement}\nendmodule\n"
        ));
        let trigger = ast::EventTrigger::cast(node(&parsed, EVENT_TRIGGER)).unwrap();
        assert_eq!(trigger.text(), statement);
        let named = trigger.event().unwrap();
        assert_eq!(named.text(), event, "{statement}");
        assert_eq!(named.selects().count(), 1, "{statement}");
        assert_eq!(
            named.segments().collect::<Vec<_>>(),
            segments,
            "{statement}"
        );
    }

    for statement in ["-> e[1];", "-> e[i];", "-> u[1].e;"] {
        let text = format!(
            "{sub}module top;\n  event e[2];\n  integer i;\n  sub u[1:0] ();\n  initial {statement}\nendmodule\n"
        );
        let parsed = Language::Verilog2005.parse(&text);
        assert!(
            parsed.is_ok(),
            "{statement} read as Verilog-2005: {}",
            parsed.render("top.v")
        );
        let trigger = ast::EventTrigger::cast(node(&parsed, EVENT_TRIGGER)).unwrap();
        assert_eq!(trigger.event().unwrap().selects().count(), 1, "{statement}");
    }
    let nonblocking = format!("{sub}module top;\n  event e[2];\n  initial ->> e[1];\nendmodule\n");
    assert!(
        !Language::Verilog2005.parse(&nonblocking).is_ok(),
        "{nonblocking}"
    );
}

#[test]
fn classes_accept_explicit_lifetimes() {
    for lifetime in ["automatic", "static"] {
        let parsed = ok(&format!(
            "module m; class {lifetime} C; int n; endclass C c; endmodule"
        ));
        let items = items(&parsed);
        let [Item::Class(class), Item::Var(handle)] = items.as_slice() else {
            panic!("unexpected module items: {items:?}");
        };
        assert_eq!(class.name(), Some("C"));
        let members: Vec<_> = class.items().map(|item| item.kind()).collect();
        let [ast::ClassItemKind::Property(n)] = members.as_slice() else {
            panic!("unexpected class members: {members:?}");
        };
        assert_eq!(n.names()[0].name(), Some("n"));
        assert_eq!(handle.names()[0].name(), Some("c"));
    }
}

#[test]
fn an_immediate_cover_leaves_the_else_to_the_enclosing_if() {
    // §16.3: `cover` takes a statement and no `else`, so the `else` is the
    // `if`'s own.
    for cover in ["cover (x)", "cover #0 (x)", "cover final (x)"] {
        let parsed = ok(&format!(
            "module m; logic x, en; int y;\n\
             always_comb if (en) {cover} y = 2; else y = 1;\n\
             endmodule"
        ));
        let assertion = node(&parsed, IMMEDIATE_ASSERTION);
        let immediate = ast::ImmediateAssertion::from_syntax(assertion.clone());
        assert_eq!(immediate.body().unwrap().text(), "y = 2;");
        assert!(immediate.action().is_none());
        assert!(
            !assertion.descendant_tokens().any(|t| t.kind() == KW_else),
            "{cover}: the else is inside the cover"
        );
        let conditional = node(&parsed, IF_STMT);
        assert!(
            conditional
                .children_with_tokens()
                .any(|child| child.kind() == KW_else),
            "{cover}: the if has no else"
        );
        let parsed = ok(&format!("module m; logic x; initial {cover}; endmodule"));
        let immediate = ast::ImmediateAssertion::from_syntax(node(&parsed, IMMEDIATE_ASSERTION));
        assert!(matches!(immediate.body().unwrap().kind(), StmtKind::Null));
    }
    // The assert and assume forms keep their action block's `else`.
    let parsed = ok("module m; logic x; initial assert (x) $display(); else $error(); endmodule");
    assert!(node(&parsed, IMMEDIATE_ASSERTION)
        .descendant_tokens()
        .any(|t| t.kind() == KW_else));
}

#[test]
fn attributes_lead_any_compilation_unit_declaration() {
    for declaration in [
        "class C; endclass",
        "virtual class C; endclass",
        "interface class C; endclass",
        "program p; endprogram",
        "property p; 1; endproperty",
        "sequence s; 1; endsequence",
        "covergroup g; endgroup",
        "import \"DPI-C\" function void f();",
        "package p; endpackage",
        "interface i; endinterface",
    ] {
        let parsed = ok(&format!("(* flag *) {declaration}\nmodule m; endmodule\n"));
        let first = parsed.syntax().children().next().unwrap();
        assert!(
            first.child_node(ATTRIBUTE).is_some() || first.descendant(ATTRIBUTE).is_some(),
            "{declaration}: the attribute is not kept with the declaration:\n{}",
            dump(&parsed.syntax())
        );
    }
}

#[test]
fn attributes_follow_the_operators_of_ieee_1800_and_stand_before_the_arguments_of_a_call() {
    let parsed = ok(concat!(
        "module m;\n",
        "  logic a, b;\n",
        "  int r;\n",
        "  class C; function int f(int x); return x; endfunction endclass\n",
        "  C c = new;\n",
        "  initial begin\n",
        "    r = a -> (* k1 *) b;\n",
        "    r = a <-> (* k2 *) b;\n",
        "    r = c.f (* k3 *) (1);\n",
        "  end\n",
        "endmodule\n",
    ));
    let implications: Vec<ast::BinaryExpr> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == BINARY_EXPR)
        .map(ast::BinaryExpr::from_syntax)
        .collect();
    assert_eq!(implications.len(), 2);
    for (implication, (operator, instance)) in implications
        .iter()
        .zip([("->", "(* k1 *)"), ("<->", "(* k2 *)")])
    {
        assert_eq!(implication.op(), Some(operator));
        assert_eq!(implication.lhs().unwrap().text(), "a");
        assert_eq!(implication.rhs().unwrap().text(), "b");
        assert_eq!(
            implication.syntax().child_node(ATTRIBUTE).unwrap().text(),
            instance
        );
    }
    let call = ast::Call::cast(node(&parsed, CALL)).unwrap();
    assert_eq!(call.callee().unwrap().name(), Some("c"));
    let arguments: Vec<String> = call
        .args()
        .unwrap()
        .exprs()
        .map(|expr| expr.text().to_owned())
        .collect();
    assert_eq!(arguments, ["1"]);
    assert_eq!(
        call.syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* k3 *)"
    );
    // The other positions of an expression take none, in IEEE 1800 as in
    // Verilog-2005.
    for source in [
        "module m; int a, b; int r; initial r = {>>{(* k *) a, b}}; endmodule",
        "module m; int a, b; int r; initial r = {(* k *) a, b}; endmodule",
    ] {
        let parsed = parse_systemverilog(source);
        let [diagnostic] = parsed.diagnostics() else {
            panic!("one diagnostic for {source}:\n{}", parsed.render("test.sv"))
        };
        assert_eq!(
            diagnostic.message,
            "an attribute instance may stand before an operand only after a unary operator, a binary operator or the `?` of a conditional",
            "{source}"
        );
        assert_eq!(parsed.syntax().text_at(diagnostic.range), "(", "{source}");
    }
}

/// An attribute instance before a declaration at the start of a task, a
/// function or a named block belongs to that declaration in IEEE 1800 as
/// well: `tf_port_declaration` takes one (§A.2.6, §A.2.7) and so does each
/// `block_item_declaration` (§A.2.8). Icarus Verilog 13.0 (`-g2012`)
/// reports a syntax error at each instance below and Verilator 5.054
/// reads each, so the grammar decides. The instance is kept inside the
/// `BLOCK_ITEM` of its declaration, and one before the first statement of
/// a body stays with the statement (§A.6.4).
#[test]
fn an_attribute_instance_before_a_declaration_of_a_body_belongs_to_the_declaration() {
    let parsed = ok(concat!(
        "module m;\n",
        "  function automatic int f((* keep *) input int a);\n",
        "    (* keep *) int x;\n",
        "    (* keep *) (* full_case *) const logic [7:0] c = 1;\n",
        "    (* keep *) type (x) t;\n",
        "    (* keep *) (* note *) typedef int byte_t;\n",
        "    (* keep *) byte_t b;\n",
        "    (* keep *) import p::*;\n",
        "    (* keep *) let big = a > 2;\n",
        "    (* note *) x = a;\n",
        "    return x;\n",
        "  endfunction\n",
        "  task t;\n",
        "    (* keep *) input int a;\n",
        "    (* keep *) output int y;\n",
        "    (* keep *) ref int r;\n",
        "    (* keep *) static int s;\n",
        "    begin : b\n",
        "      (* keep *) parameter P = 1;\n",
        "      (* keep *) localparam L = 2;\n",
        "      (* keep *) event e;\n",
        "      (* keep *) var logic v;\n",
        "      (* keep *) enum { A, B } choice;\n",
        "      lbl: (* note *) v = a;\n",
        "    end\n",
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
    // The attribute of a header port stays inside the `TF_PORT`.
    let function = ast::FunctionDecl::cast(node(&parsed, FUNCTION_DECL)).unwrap();
    let port = function.ports().next().unwrap();
    assert_eq!(port.text(), "(* keep *) input int a");
    assert_eq!(
        port.syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* keep *)"
    );
    assert_eq!(
        opening(function.items().collect()),
        [
            vec!["(* keep *)", "int x;"],
            vec!["(* keep *)", "(* full_case *)", "const logic [7:0] c = 1;"],
            vec!["(* keep *)", "type (x) t;"],
            vec!["(* keep *)", "(* note *)", "typedef int byte_t;"],
            vec!["(* keep *)", "byte_t b;"],
            vec!["(* keep *)", "import p::*;"],
            vec!["(* keep *)", "let big = a > 2;"],
        ]
    );
    let statements: Vec<Stmt> = function.statements().collect();
    let texts: Vec<&str> = statements.iter().map(|stmt| stmt.text()).collect();
    assert_eq!(texts, ["(* note *) x = a;", "return x;"]);
    assert_eq!(
        statements[0].syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* note *)"
    );
    assert!(statements[1].syntax().child_node(ATTRIBUTE).is_none());

    let task = ast::TaskDecl::cast(node(&parsed, TASK_DECL)).unwrap();
    assert_eq!(
        opening(task.items().collect()),
        [
            vec!["(* keep *)", "input int a"],
            vec!["(* keep *)", "output int y"],
            vec!["(* keep *)", "ref int r"],
            vec!["(* keep *)", "static int s;"],
        ]
    );
    let statements: Vec<Stmt> = task.statements().collect();
    assert_eq!(statements.len(), 1);
    let StmtKind::Seq(block) = statements[0].kind() else {
        panic!("the body is a named block, {}", statements[0].text())
    };
    assert_eq!(block.name(), Some("b"));
    assert_eq!(
        opening(block.items().collect()),
        [
            vec!["(* keep *)", "parameter P = 1;"],
            vec!["(* keep *)", "localparam L = 2;"],
            vec!["(* keep *)", "event e;"],
            vec!["(* keep *)", "var logic v;"],
            vec!["(* keep *)", "enum { A, B } choice;"],
        ]
    );
    let statements: Vec<Stmt> = block.statements().collect();
    assert_eq!(statements.len(), 1);
    assert_eq!(statements[0].text(), "lbl: (* note *) v = a;");
    assert_eq!(
        statements[0].syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* note *)"
    );
}

#[test]
fn qualified_constraints_keep_their_qualifiers() {
    let parsed = ok(concat!(
        "class C;\n",
        "  rand int a;\n",
        "  extern static constraint c;\n",
        "  static constraint d { a < 3; }\n",
        "endclass\n",
        "static constraint C::c { a < 2; }\n",
        "virtual class V;\n",
        "  rand int a;\n",
        "  pure static constraint p;\n",
        "endclass\n",
    ));
    let constraints: Vec<ast::ConstraintDecl> = parsed
        .syntax()
        .descendants()
        .filter(|inner| inner.kind() == CONSTRAINT_DECL)
        .map(ast::ConstraintDecl::from_syntax)
        .collect();
    let [prototype, defined, outside, pure] = constraints.as_slice() else {
        panic!("unexpected constraints: {}", constraints.len());
    };
    assert!(prototype.is_extern() && prototype.is_static());
    assert!(defined.is_static() && defined.block().is_some());
    assert!(outside.is_static() && outside.block().is_some());
    assert_eq!(outside.qualified_name().unwrap().text(), "C::c");
    assert!(pure.is_pure() && pure.is_static());
}

#[test]
fn constraints_read_unique_values_and_the_implication_operators() {
    ok(concat!(
        "class C;\n",
        "  rand int a, b;\n",
        "  constraint c {\n",
        "    unique {a, 0};\n",
        "    unique {a, [0:3]};\n",
        "    unique {a+1, b};\n",
        "    if (a -> b) a;\n",
        "    if (a <-> b) a;\n",
        "    a <-> b;\n",
        "    a -> { b; }\n",
        "    a -> b;\n",
        "  }\n",
        "endclass\n",
    ));
    // `a -> { b; }` stays the implication into a constraint set.
    let parsed = ok("class C; rand int a, b; constraint c { a -> { b; } } endclass");
    let item = node(&parsed, CONSTRAINT_ITEM);
    assert!(ast::ConstraintItem::from_syntax(item).set().is_some());
}

#[test]
fn malformed_dpi_declarations_are_rejected() {
    for source in [
        "import \"DPI-C\" xyz foo();",
        "import \"DPI-C\" pure context function int f();",
        "import \"DPI-C\" pure task t();",
        "export \"DPI-C\" context task t;",
        "export \"DPI-C\" function int f(input int a);",
        "export \"DPI-C\" function C::f;",
        "export \"DPI-C\" task C::t;",
        "export \"DPI-C\" c_name = function new;",
        "export \"DPI-C\" task new;",
        "import \"DPI-C\" function new();",
        "import \"DPI-C\" task new();",
        "import \"DPI-C\" function int C::f();",
        "import \"DPI-C\" task C::t();",
    ] {
        let wrapped = format!("module m; {source} endmodule");
        assert!(!parse_systemverilog(&wrapped).is_ok(), "{source}");
    }
    for source in [
        "import \"DPI-C\" context task t();",
        "import \"DPI-C\" pure function int f(int a);",
        "import \"DPI-C\" c_name = function pkg::word_t sv_f();",
        "import \"DPI-C\" task \\new ();",
        "export \"DPI-C\" c_name = function sv_f;",
        "export \"DPI-C\" task sv_t;",
    ] {
        ok(&format!("module m; {source} endmodule"));
    }
}

#[test]
fn a_dpi_declaration_in_a_class_or_a_subroutine_is_reported_once_and_read_past() {
    // `dpi_import_export` is no `class_item` and no `block_item_declaration`
    // (§A.1.4, §A.1.9). Each declaration gets one diagnostic at its keyword,
    // and what follows it is read as written.
    for (declaration, keyword) in [
        ("import \"DPI-C\" function void f();", "import"),
        (
            "import \"DPI-C\" context c_f = function int f(input int a);",
            "import",
        ),
        ("import \"DPI-C\" task t();", "import"),
        ("export \"DPI-C\" function g;", "export"),
    ] {
        let mut sources = vec![
            format!("module m; class C; {declaration} int x; endclass endmodule"),
            format!("module m; interface class I; {declaration} endclass endmodule"),
        ];
        // `export` is not read where a statement may stand, which reports it
        // as no statement.
        if keyword == "import" {
            sources.push(format!(
                "module m; function void h(); {declaration} endfunction endmodule"
            ));
        }
        for source in sources {
            let source = format!("{source}\nmodule n; endmodule");
            let parsed = parse_systemverilog(&source);
            let rendered = parsed.render("t.sv");
            let column = source.find(keyword).unwrap() + 1;
            assert_eq!(parsed.diagnostics().len(), 1, "{source}\n{rendered}");
            assert!(
                rendered.contains(&format!(
                    "t.sv:1:{column}: error: a DPI {keyword} declaration is not allowed here"
                )),
                "{source}\n{rendered}"
            );
            assert_eq!(parsed.syntax().text(), source.as_str());
        }
    }
}

#[test]
fn packed_implicit_types_in_assertion_ports() {
    for decl in ["property", "sequence"] {
        for signing in ["", "signed ", "unsigned "] {
            let parsed = ok(&format!(
                "module m(input logic clk, input logic [3:0] a);
                 {decl} p({signing}[3:0] v); v == 2; end{decl}
                 assert property (@(posedge clk) p(a)); endmodule"
            ));
            let port = ast::TfPort::from_syntax(node(&parsed, TF_PORT));
            assert_eq!(port.name(), Some("v"));
            assert_eq!(port.syntax().child_node(DIMENSION).unwrap().text(), "[3:0]");
        }
    }
}

#[test]
fn class_handles_in_solve_and_foreach_paths() {
    for handle in ["this", "super", "this.super"] {
        let parsed = ok(&format!(
            "class Base; rand int a, b, arr[2][3]; endclass
             class C extends Base;
               constraint c {{
                 solve {handle}.a before {handle}.b;
                 foreach ({handle}.arr[i,j]) arr[i][j] > 0;
               }}
               function void f(); foreach ({handle}.arr[i,j]) arr[i][j]++; endfunction
             endclass"
        ));
        let solve = ast::SolveBefore::from_syntax(node(&parsed, SOLVE_BEFORE));
        assert_eq!(solve.solved()[0].text(), format!("{handle}.a"));
        assert_eq!(solve.before()[0].text(), format!("{handle}.b"));
        let constraint = node(&parsed, PROPERTY_IF);
        assert_eq!(
            constraint.child_node(PATH_EXPR).unwrap().text(),
            format!("{handle}.arr")
        );
        let stmt = ast::ForeachStmt::from_syntax(node(&parsed, FOREACH_STMT));
        assert_eq!(
            stmt.array().unwrap().segments().collect::<Vec<_>>(),
            handle.split('.').chain(["arr"]).collect::<Vec<_>>()
        );
        assert_eq!(stmt.loop_variables(), ["i", "j"]);
    }
    for invalid in [
        "solve this before b;",
        "solve a before super;",
        "solve this.super before b;",
    ] {
        let source = format!("class C; rand int a, b; constraint c {{ {invalid} }} endclass");
        assert!(!parse_systemverilog(&source).is_ok(), "{invalid}");
    }
}

#[test]
fn class_recovery_reports_a_stray_token_and_keeps_the_next_member() {
    let source = "class C; int a; + int b; endclass";
    let parsed = parse_systemverilog(source);
    assert_eq!(parsed.syntax().text(), source);
    let [diagnostic] = parsed.diagnostics() else {
        panic!("expected one diagnostic: {}", parsed.render("test.sv"));
    };
    let (start, end) = diagnostic.range.as_usize();
    assert_eq!(&source[start..end], "+");
    let class = ast::ClassDecl::from_syntax(node(&parsed, CLASS_DECL));
    assert_eq!(
        class
            .items()
            .map(|member| member.text().to_owned())
            .collect::<Vec<_>>(),
        ["int a;", "int b;"]
    );
}

#[test]
fn assertion_keywords_select_the_permitted_forms() {
    for keyword in ["assert", "assume", "restrict", "cover"] {
        let item = format!("{keyword} sequence (@(posedge clk) a);");
        for prefix in ["", "initial "] {
            let source = format!("module m(input clk, a); {prefix}{item} endmodule");
            assert_eq!(
                parse_systemverilog(&source).is_ok(),
                keyword == "cover",
                "{source}"
            );
        }
    }
    for keyword in ["assert", "assume", "cover"] {
        for delay in ["#2", "#0 + 1", "#(0)", "#0ns", "#1'd0"] {
            let source = format!("module m(input a); initial {keyword} {delay} (a); endmodule");
            assert!(!parse_systemverilog(&source).is_ok(), "{source}");
        }
        for zero in ["#0", "# 00", "#0_0"] {
            ok(&format!(
                "module m(input a); initial {keyword} {zero} (a); endmodule"
            ));
        }
    }
    assert!(!parse_systemverilog("module m; initial restrict (1); endmodule").is_ok());
    ok("module m(input clk, a); initial restrict property (@(posedge clk) a); endmodule");
}

#[test]
fn constraint_qualifiers_and_unique_lists_follow_their_productions() {
    for declaration in [
        "pure extern constraint c;",
        "static static constraint c { 1; }",
        "static extern constraint c;",
        "extern constraint c { 1; }",
        "pure constraint c { 1; }",
        "constraint c { unique a; }",
        "constraint c { unique {}; }",
    ] {
        let source = format!("virtual class C; rand int a; {declaration} endclass");
        assert!(!parse_systemverilog(&source).is_ok(), "{declaration}");
    }
    ok("class C; constraint c; static constraint d; endclass");
}

#[test]
fn a_named_cycle_delay_leaves_the_next_operand_in_the_sequence() {
    let parsed = ok("module m(input clk, a, b); parameter N = 2;
         assert property (@(posedge clk) a ##N (b)); endmodule");
    let delay = ast::CycleDelay::from_syntax(node(&parsed, CYCLE_DELAY));
    assert_eq!(delay.count().unwrap().text(), "N");
    assert_eq!(delay.syntax().text(), "##N");
    let sequence = node(&parsed, SEQUENCE_EXPR);
    assert!(sequence.text().ends_with("(b)"), "{}", sequence.text());
    ok("package p; parameter N = 1; endpackage
        module m(input clk, a, b);
         assert property (@(posedge clk) a ##p::N (b)); endmodule");
}

#[test]
fn foreach_arrays_keep_package_scopes_and_instance_selects() {
    let parsed = ok("package p; int values[2]; endpackage
        module m; initial foreach (p::values[i]) p::values[i] = i; endmodule");
    let stmt = ast::ForeachStmt::from_syntax(node(&parsed, FOREACH_STMT));
    assert_eq!(stmt.array().unwrap().syntax().text(), "p::values");
    assert_eq!(stmt.loop_variables(), ["i"]);

    let parsed = ok("package p; int values[2]; endpackage
        class C; rand int r; constraint c { foreach (p::values[i]) r > p::values[i]; } endclass");
    let item = node(&parsed, PROPERTY_IF);
    assert_eq!(item.child_node(PATH_EXPR).unwrap().text(), "p::values");

    let parsed = ok("module m; initial foreach (inst[0].a[i]) inst[0].a[i] = i; endmodule");
    let stmt = ast::ForeachStmt::from_syntax(node(&parsed, FOREACH_STMT));
    assert_eq!(stmt.array().unwrap().syntax().text(), "inst[0].a");
    assert_eq!(stmt.loop_variables(), ["i"]);

    let parsed = ok("module m; int a[2][3]; initial foreach (a[i, j]) a[i][j] = 0; endmodule");
    let stmt = ast::ForeachStmt::from_syntax(node(&parsed, FOREACH_STMT));
    assert_eq!(stmt.array().unwrap().syntax().text(), "a");
    assert_eq!(stmt.loop_variables(), ["i", "j"]);
}

#[test]
fn foreach_loop_variable_slots_keep_the_position_of_an_empty_one() {
    fn slots(source: &str) -> Vec<Option<String>> {
        let parsed = ok(source);
        ast::ForeachStmt::from_syntax(node(&parsed, FOREACH_STMT))
            .loop_variable_slots()
            .into_iter()
            .map(|name| name.map(|name| name.text().to_owned()))
            .collect()
    }
    let named = |names: &[Option<&str>]| -> Vec<Option<String>> {
        names
            .iter()
            .map(|name| name.map(|name| name.to_owned()))
            .collect()
    };
    assert_eq!(
        slots("module m; int a[2][3]; initial foreach (a[i, j]) a[i][j] = 0; endmodule"),
        named(&[Some("i"), Some("j")])
    );
    assert_eq!(
        slots("module m; int a[2][3][4]; initial foreach (a[i, , j]) a[i][j][0] = 0; endmodule"),
        named(&[Some("i"), None, Some("j")])
    );
    assert_eq!(
        slots("module m; int a[2][3]; initial foreach (a[, j]) a[0][j] = 0; endmodule"),
        named(&[None, Some("j")])
    );
    assert_eq!(
        slots("module m; initial foreach (inst[0].a[i]) inst[0].a[i] = 0; endmodule"),
        named(&[Some("i")])
    );
}

#[test]
fn extern_design_headers_end_at_their_semicolon() {
    for (keyword, kind) in [
        ("module", MODULE_DECL),
        ("macromodule", MODULE_DECL),
        ("interface", INTERFACE_DECL),
        ("program", PROGRAM_DECL),
    ] {
        for (prefix, header) in [
            ("extern", "m;"),
            (
                "(* keep *) extern",
                "automatic m #(parameter N = 4)(input logic [N-1:0] a);",
            ),
            ("extern (* keep *)", "static m(a, b);"),
        ] {
            let declaration = format!("{prefix} {keyword} {header}");
            let source = format!("{declaration}\nmodule good; wire body; endmodule");
            let parsed = ok(&source);
            let file = ast::SourceFile::from_syntax(parsed.syntax());
            let descriptions: Vec<_> = file.descriptions().collect();
            assert_eq!(descriptions.len(), 2);
            assert_eq!(descriptions[0].syntax().kind(), kind);
            assert_eq!(descriptions[0].name(), Some("m"));
            assert_eq!(descriptions[0].syntax().text(), declaration);
            assert_eq!(
                descriptions[1].syntax().text(),
                "module good; wire body; endmodule"
            );
        }
    }
    assert!(parse("module m; reg extern; endmodule").is_ok());
}

#[test]
fn extern_design_headers_in_module_and_interface_bodies() {
    for (outer, end, headers) in [
        (
            "module",
            "endmodule",
            &["module", "macromodule", "interface", "program"][..],
        ),
        ("interface", "endinterface", &["interface", "program"][..]),
    ] {
        for keyword in headers {
            let header = format!("extern {keyword} inner(input a);");
            let source = format!("{outer} outer; wire a; (* keep *) {header} wire b; {end}");
            let parsed = ok(&source);
            let body = parsed.syntax().children().next().unwrap();
            let items: Vec<_> = body.child_nodes(MODULE_ITEM).map(Item::from_node).collect();
            assert_eq!(items.len(), 3);
            assert_eq!(items[1].syntax().text(), header);
            assert_eq!(items[2].kind(), NET_DECL);
        }
    }
    for item in [
        "generate extern program p; endgenerate",
        "if (1) begin : g extern program p; end",
    ] {
        let source = format!("module m; {item} endmodule");
        assert!(!parse_systemverilog(&source).is_ok(), "{source}");
    }
}

#[test]
fn a_program_nests_in_a_module_and_has_an_external_header() {
    let parsed =
        ok("module top; program p; initial $display(\"nested program ran\"); endprogram endmodule");
    let program = ast::ProgramDecl::from_syntax(node(&parsed, PROGRAM_DECL));
    assert_eq!(program.name(), Some("p"));

    let source = "extern program P(input bit x); program P(input bit x); endprogram";
    let parsed = ok(source);
    let programs: Vec<_> = parsed
        .syntax()
        .children()
        .filter(|child| child.kind() == PROGRAM_DECL)
        .collect();
    assert_eq!(programs.len(), 2);
    assert_eq!(programs[0].text(), "extern program P(input bit x);");
    assert_eq!(programs[1].text(), "program P(input bit x); endprogram");
    assert!(!parse_systemverilog("extern program P(input bit x)").is_ok());
}

#[test]
fn open_ended_ranges_have_no_exact_count() {
    let parsed = ok("module m(input clk, a, b);
         assert property (@(posedge clk) a ##2 b ##[2:3] a ##[2:$] b);
         assert property (@(posedge clk) a [*3] ##1 b [*3:4] ##1 a [*3:$] ##1 b [*]); endmodule");
    let counts: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|n| n.kind() == CYCLE_DELAY)
        .map(|node| {
            ast::CycleDelay::from_syntax(node)
                .count()
                .map(|c| c.text().to_string())
        })
        .collect();
    assert_eq!(
        counts,
        [
            Some("2".into()),
            None,
            None,
            Some("1".into()),
            Some("1".into()),
            Some("1".into())
        ]
    );
    let counts: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|n| n.kind() == SEQUENCE_REPEAT)
        .map(|node| {
            ast::SequenceRepeat::from_syntax(node)
                .count()
                .map(|c| c.text().to_string())
        })
        .collect();
    assert_eq!(counts, [Some("3".into()), None, None, None]);
}

#[test]
fn a_nested_program_parses_after_other_items_and_after_another_program() {
    for source in [
        "module top; wire w; program p1; initial $display(\"1\"); endprogram assign w = 1'b0; endmodule",
        "module top; program p1; initial $display(\"1\"); endprogram program p3; initial $display(\"3\"); endprogram endmodule",
        "interface ifc; logic x; program p; initial $display(\"i\"); endprogram endinterface",
    ] {
        let parsed = ok(source);
        let programs = parsed
            .syntax()
            .descendants()
            .filter(|n| n.kind() == PROGRAM_DECL)
            .count();
        assert_eq!(programs, source.matches("endprogram").count(), "{source}");
    }
}

/// The declarations of a body, by kind and name, and the other items by
/// kind alone.
fn nested_in(body: &SyntaxNode) -> Vec<(SyntaxKind, Option<String>)> {
    body.child_nodes(MODULE_ITEM)
        .map(Item::from_node)
        .map(|item| match &item {
            Item::Module(module) => (MODULE_DECL, module.name().map(str::to_string)),
            Item::Interface(interface) => (INTERFACE_DECL, interface.name().map(str::to_string)),
            Item::Program(program) => (PROGRAM_DECL, program.name().map(str::to_string)),
            item => (item.kind(), None),
        })
        .collect()
}

#[test]
fn a_module_and_an_interface_are_declared_inside_a_module() {
    // §A.1.4 `non_port_module_item` holds a `module_declaration` and an
    // `interface_declaration` (§23.4, §25.3). Each is read through its own
    // closing keyword: the item after it is an item of the module around
    // it, and the module after that one is a description of its own.
    for (keyword, declaration, kind) in [
        (
            "module",
            "module inner;\n    initial $display(\"inner\");\n  endmodule",
            MODULE_DECL,
        ),
        (
            "macromodule",
            "macromodule inner;\n    wire w;\n  endmodule : inner",
            MODULE_DECL,
        ),
        (
            "module",
            "module automatic inner #(parameter N = 1)(input wire a);\n  endmodule",
            MODULE_DECL,
        ),
        (
            "interface",
            "interface inner; endinterface",
            INTERFACE_DECL,
        ),
        (
            "interface",
            "interface inner(input logic clk);\n    logic v;\n    modport m(input v);\n  endinterface : inner",
            INTERFACE_DECL,
        ),
    ] {
        let top = format!("module top;\n  {declaration}\n  wire after_inner;\nendmodule");
        let source = format!("{top}\nmodule following; endmodule\n");
        let parsed = ok(&source);
        let descriptions: Vec<_> = ast::SourceFile::from_syntax(parsed.syntax())
            .descriptions()
            .collect();
        let [Description::Module(outer), Description::Module(following)] = descriptions.as_slice()
        else {
            panic!("{source}\nunexpected descriptions: {descriptions:?}");
        };
        assert_eq!(outer.name(), Some("top"));
        assert_eq!(outer.syntax().text(), top);
        assert_eq!(following.syntax().text(), "module following; endmodule");
        assert_eq!(
            nested_in(outer.syntax()),
            [(kind, Some("inner".to_string())), (NET_DECL, None)],
            "{source}"
        );
        let items: Vec<Item> = outer.items().collect();
        assert_eq!(items[0].syntax().text(), declaration);
        assert_eq!(items[0].kind(), kind);
        assert_eq!(items[0].syntax().first_token_text(), Some(keyword));
        assert_eq!(items[1].syntax().text(), "wire after_inner;");
    }
}

#[test]
fn nested_declarations_stand_beside_programs_and_external_headers() {
    // Every design element a module holds (§A.1.4), in one body, each
    // with the attribute instances of its item, and modules in modules.
    let source = concat!(
        "module top;\n",
        "  extern module e(input a);\n",
        "  (* keep *) program p; initial $display(\"p\"); endprogram\n",
        "  (* keep *) module inner;\n",
        "    module innermost; endmodule\n",
        "    interface bus; endinterface\n",
        "    wire in_inner;\n",
        "  endmodule\n",
        "  (* keep *) interface bus;\n",
        "    interface leaf; endinterface\n",
        "    program q; endprogram\n",
        "    extern interface x;\n",
        "  endinterface\n",
        "  inner i();\n",
        "  bus b();\n",
        "endmodule\n",
    );
    let parsed = ok(source);
    let top = parsed.syntax().children().next().unwrap();
    let items: Vec<Item> = top.child_nodes(MODULE_ITEM).map(Item::from_node).collect();
    let kinds: Vec<_> = items.iter().map(Item::kind).collect();
    assert_eq!(
        kinds,
        [
            MODULE_DECL,
            PROGRAM_DECL,
            MODULE_DECL,
            INTERFACE_DECL,
            INSTANTIATION,
            INSTANTIATION
        ]
    );
    assert!(matches!(items[0], Item::ExternHeader(_)));
    let Item::Program(program) = &items[1] else {
        panic!("not a program: {:?}", items[1]);
    };
    assert_eq!(program.name(), Some("p"));
    assert_eq!(items[1].syntax().kind(), PROGRAM_DECL);
    assert!(matches!(program.items().next(), Some(Item::Process(_))));
    let Item::Module(inner) = &items[2] else {
        panic!("not a module: {:?}", items[2]);
    };
    assert_eq!(
        nested_in(inner.syntax()),
        [
            (MODULE_DECL, Some("innermost".to_string())),
            (INTERFACE_DECL, Some("bus".to_string())),
            (NET_DECL, None)
        ]
    );
    let Item::Interface(bus) = &items[3] else {
        panic!("not an interface: {:?}", items[3]);
    };
    assert_eq!(
        nested_in(bus.syntax())[0],
        (INTERFACE_DECL, Some("leaf".to_string()))
    );
    assert_eq!(
        nested_in(bus.syntax())[1],
        (PROGRAM_DECL, Some("q".to_string()))
    );
    assert!(matches!(bus.items().nth(2), Some(Item::ExternHeader(_))));
    // The attribute instances are those of the item, as for any other.
    for item in [1, 2, 3] {
        let node = top.child_nodes(MODULE_ITEM).nth(item).unwrap();
        assert_eq!(node.child_node(ATTRIBUTE).unwrap().text(), "(* keep *)");
    }
}

#[test]
fn a_declaration_nests_only_where_the_grammar_holds_it() {
    // An interface holds interfaces and no module (§A.1.6
    // `non_port_interface_item`), a program and a package hold neither
    // (§A.1.7, §A.1.11), and no generate construct holds a description
    // (§A.4.2). `interface class` is a class (§A.1.2).
    ok("interface i; interface inner; endinterface logic v; endinterface");
    ok("module m; interface class ic; endclass endmodule");
    for (source, message) in [
        (
            "interface i; module inner; endmodule endinterface",
            "expected `endinterface`, found `module`",
        ),
        (
            "program p; module inner; endmodule endprogram",
            "expected `endprogram`, found `module`",
        ),
        (
            "program p; interface inner; endinterface endprogram",
            "expected `endprogram`, found `interface`",
        ),
        (
            "package p; module inner; endmodule endpackage",
            "expected `endpackage`, found `module`",
        ),
        (
            "module m; generate module inner; endmodule endgenerate endmodule",
            "expected `endgenerate`, found `module`",
        ),
        (
            "module m; if (1) begin : g interface inner; endinterface end endmodule",
            "expected `end`, found `interface`",
        ),
    ] {
        let parsed = parse_systemverilog(source);
        assert_eq!(parsed.syntax().text(), source);
        assert_eq!(
            parsed.diagnostics()[0].message,
            message,
            "{source}\n{}",
            parsed.render("test.sv")
        );
    }
    // IEEE 1364-2005 nests no module (§A.1.4).
    let source = "module top; module inner; endmodule endmodule";
    assert!(parse_systemverilog(source).is_ok());
    let verilog = parse(source);
    assert_eq!(
        verilog.diagnostics()[0].message,
        "expected a module item, found `module`"
    );
}

#[test]
fn a_nested_declaration_without_its_closer_ends_where_the_body_around_it_does() {
    // The declaration lacks its own closing keyword, so it is reported
    // where the keyword of the body around it stands, which still closes
    // that body: one diagnostic, and the description after it is whole.
    for (source, at, message) in [
        (
            "module m;\n  interface x;\n  wire w;\nendmodule\nmodule n; endmodule\n",
            "endmodule",
            "expected `endinterface`, found `endmodule`",
        ),
        (
            "interface i;\n  interface x;\nendinterface\nmodule n; endmodule\n",
            "module n",
            "expected `endinterface`, found `module`",
        ),
        (
            "module m;\n  module a;\n    interface x;\n  endmodule\nendmodule\nmodule n; endmodule\n",
            "endmodule",
            "expected `endinterface`, found `endmodule`",
        ),
    ] {
        let parsed = parse_systemverilog(source);
        assert_eq!(parsed.syntax().text(), source);
        assert_eq!(
            parsed.render("test.sv").lines().count(),
            1,
            "{source}\n{}",
            parsed.render("test.sv")
        );
        assert_eq!(parsed.diagnostics()[0].message, message, "{source}");
        let span = parsed
            .line_index()
            .span(source, parsed.diagnostics()[0].range.start);
        assert_eq!(
            (span.line, span.column),
            position(source, at),
            "{source}"
        );
        let last = parsed.syntax().children().last().unwrap();
        assert_eq!(last.text(), "module n; endmodule", "{source}");
    }
}

#[test]
fn deeply_nested_modules_are_reported_not_a_crash() {
    // Modules nest without a bound in the grammar (§A.1.4). The depth is
    // counted as it is for statements, and the module after the deep one
    // is read.
    for (open, close) in [
        ("module m; ", "endmodule "),
        ("interface i; ", "endinterface "),
    ] {
        let source = format!(
            "module top; {}wire w; {}endmodule\nmodule last; endmodule\n",
            open.repeat(600),
            close.repeat(600)
        );
        assert_nesting_reported(parse_systemverilog, source);
    }
}

#[test]
fn checkers_are_read_at_the_compilation_unit_and_in_a_module() {
    // §A.1.5 `checker_declaration`: a description at the compilation-unit
    // scope, an item of a body, and a checker in a checker.
    let source = concat!(
        "checker check_valid(input bit clk, input bit valid);\n",
        "  assert property (@(posedge clk) valid);\n",
        "endchecker : check_valid\n",
        "module top(input bit clk, valid);\n",
        "  check_valid u(clk, valid);\n",
        "  checker inner;\n",
        "    checker innermost;\n",
        "    endchecker\n",
        "    int x;\n",
        "  endchecker\n",
        "  int y;\n",
        "endmodule\n",
        "checker c;\n",
        "endchecker\n",
        "module last; endmodule\n",
    );
    let parsed = ok(source);
    let descriptions: Vec<Description> = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .descriptions()
        .collect();
    let [Description::Checker(unit), Description::Module(module), Description::Checker(empty), Description::Module(last)] =
        descriptions.as_slice()
    else {
        panic!("unexpected descriptions: {descriptions:?}");
    };
    assert_eq!(unit.name(), Some("check_valid"));
    assert_eq!(unit.end_label(), Some("check_valid"));
    assert_eq!(
        unit.text(),
        "checker check_valid(input bit clk, input bit valid);\n  assert property (@(posedge clk) valid);\nendchecker : check_valid"
    );
    let unit_items: Vec<ast::CheckerItem> = unit.items().collect();
    assert_eq!(unit_items.len(), 1);
    assert!(matches!(
        unit_items[0].kind(),
        CheckerItemKind::Assertion(node) if node.kind() == CONCURRENT_ASSERTION
    ));
    assert_eq!(descriptions[1].name(), Some("top"));
    assert_eq!(descriptions[3].name(), Some("last"));
    assert_eq!(last.items().count(), 0);

    let items: Vec<Item> = module.items().collect();
    assert_eq!(
        items.iter().map(Item::kind).collect::<Vec<_>>(),
        [INSTANTIATION, CHECKER_DECL, VAR_DECL]
    );
    let Item::Checker(inner) = &items[1] else {
        panic!("the checker is not an item of the module: {items:?}");
    };
    assert_eq!(inner.name(), Some("inner"));
    assert!(inner.ports().is_none());
    assert_eq!(inner.end_label(), None);
    assert_eq!(
        inner.text(),
        "checker inner;\n    checker innermost;\n    endchecker\n    int x;\n  endchecker"
    );
    let inner_items: Vec<ast::CheckerItem> = inner.items().collect();
    assert_eq!(inner_items.len(), 2);
    let CheckerItemKind::Checker(nested) = inner_items[0].kind() else {
        panic!(
            "the first item is not a nested checker: {:?}",
            inner_items[0].kind()
        );
    };
    assert_eq!(nested.name(), Some("innermost"));
    assert_eq!(nested.text(), "checker innermost;\n    endchecker");
    assert_eq!(nested.items().count(), 0);
    assert!(matches!(
        inner_items[1].kind(),
        CheckerItemKind::Data(decl) if decl.names().len() == 1
    ));
    assert_eq!(items[2].syntax().text(), "int y;");

    assert_eq!(empty.name(), Some("c"));
    assert!(empty.ports().is_none());
    assert_eq!(empty.items().count(), 0);
    assert_eq!(empty.end_label(), None);
    assert_eq!(empty.text(), "checker c;\nendchecker");
}

#[test]
fn checker_ports_keep_their_directions_types_and_defaults() {
    // §A.1.5 `checker_port_item`: `[input | output] property_formal_type
    // name [property_actual_arg]`.
    let parsed = ok(concat!(
        "checker c ((* keep *) input logic [3:0] a, output bit b, untyped u,\n",
        "            sequence s, property p, logic q = 1, input logic r = a,\n",
        "            input logic [1:0] v [2], input logic t = a |-> b,\n",
        "            input logic w = a ##1 b, input event ev = posedge a iff b,\n",
        "            untyped edges = a or (negedge b, posedge a),\n",
        "            property clocked = @(posedge a) b, input bit last);\n",
        "endchecker\n",
    ));
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    let ports: Vec<ast::TfPort> = checker.ports().unwrap().ports().collect();
    let port = |name: &str| {
        ports
            .iter()
            .find(|port| port.name() == Some(name))
            .unwrap_or_else(|| panic!("no port {name}"))
    };
    assert_eq!(ports.len(), 14);
    assert_eq!(
        ports.iter().map(|p| p.name()).collect::<Vec<_>>(),
        [
            Some("a"),
            Some("b"),
            Some("u"),
            Some("s"),
            Some("p"),
            Some("q"),
            Some("r"),
            Some("v"),
            Some("t"),
            Some("w"),
            Some("ev"),
            Some("edges"),
            Some("clocked"),
            Some("last"),
        ]
    );
    assert_eq!(port("a").direction(), Some("input"));
    assert_eq!(port("b").direction(), Some("output"));
    for undirected in ["u", "s", "p", "q"] {
        assert_eq!(port(undirected).direction(), None, "{undirected}");
        assert!(!port(undirected).is_local(), "{undirected}");
    }
    assert_eq!(
        port("a").syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* keep *)"
    );
    assert_eq!(
        port("a").syntax().child_node(DIMENSION).unwrap().text(),
        "[3:0]"
    );
    assert_eq!(port("u").text(), "untyped u");
    assert_eq!(port("s").text(), "sequence s");
    assert_eq!(port("p").text(), "property p");
    assert_eq!(port("q").text(), "logic q = 1");
    assert_eq!(
        port("v")
            .syntax()
            .descendant(UNPACKED_DIMENSION)
            .unwrap()
            .text(),
        "[2]"
    );
    assert_eq!(port("a").default_value(), None);
    assert_eq!(port("q").default_value().unwrap().text(), "1");
    assert_eq!(port("r").default_value().unwrap().text(), "a");
    let property = port("t").default_value().unwrap();
    assert_eq!(property.kind(), PROPERTY_EXPR);
    assert_eq!(property.text(), "a |-> b");
    let sequence = port("w").default_value().unwrap();
    assert_eq!(sequence.kind(), SEQUENCE_EXPR);
    assert_eq!(sequence.text(), "a ##1 b");
    for (name, event) in [
        ("ev", "posedge a iff b"),
        ("edges", "a or (negedge b, posedge a)"),
    ] {
        let default = port(name).default_value().unwrap();
        assert_eq!(default.kind(), EVENT_EXPR);
        assert_eq!(default.text(), event);
    }
    let clocked = port("clocked").default_value().unwrap();
    assert_ne!(clocked.kind(), EVENT_EXPR);
    assert_eq!(clocked.text(), "@(posedge a) b");
    assert!(port("last").default_value().is_none());
    // A checker takes no parameter port list (§17.2): one diagnostic.
    let header = "checker c #(parameter int N = 1) (input logic a);\nendchecker\n";
    let parsed = round_trip(header);
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:1:11: error: a checker has no parameter port list\n"
    );
    assert_eq!(parsed.diagnostics().len(), 1);

    // No other direction and no `local` makes a port.
    for (header, diagnostic) in [
        (
            "checker c (inout logic a);\nendchecker\n",
            "test.sv:1:12: error: expected a name\n",
        ),
        (
            "checker c (local input logic a);\nendchecker\n",
            "test.sv:1:12: error: expected a name\n",
        ),
    ] {
        let parsed = round_trip(header);
        let rendered = parsed.render("test.sv");
        assert!(rendered.starts_with(diagnostic), "{header}{rendered}");
        assert!(!parsed.is_ok(), "{header}");
    }
}

/// What each item of a checker body declares, as a word.
fn checker_item_words(items: &[ast::CheckerItem]) -> Vec<&'static str> {
    items
        .iter()
        .map(|item| match item.kind() {
            CheckerItemKind::Data(_) => "data",
            CheckerItemKind::Typedef(_) => "typedef",
            CheckerItemKind::Import(_) => "import",
            CheckerItemKind::Nettype(_) => "nettype",
            CheckerItemKind::Function(_) => "function",
            CheckerItemKind::Checker(_) => "checker",
            CheckerItemKind::Property(_) => "property",
            CheckerItemKind::Sequence(_) => "sequence",
            CheckerItemKind::Let(_) => "let",
            CheckerItemKind::Covergroup(_) => "covergroup",
            CheckerItemKind::Genvar(_) => "genvar",
            CheckerItemKind::Clocking(_) => "clocking",
            CheckerItemKind::DefaultDisable(_) => "default-disable",
            CheckerItemKind::Assertion(_) => "assertion",
            CheckerItemKind::Process(_) => "process",
            CheckerItemKind::Assign(_) => "assign",
            CheckerItemKind::Instantiation(_) => "instantiation",
            CheckerItemKind::Empty => "empty",
            CheckerItemKind::Generate(_) => "generate",
            CheckerItemKind::Task(_) => "task",
            CheckerItemKind::Error(_) => "error",
        })
        .collect()
}

#[test]
fn checker_items_are_read_by_their_kinds() {
    // §A.1.8 `checker_or_generate_item`: the declarations, the generate items and the
    // assertions a checker admits, each in a `CHECKER_ITEM` of its own.
    let parsed = ok(concat!(
        "package p; typedef int word_t; endpackage\n",
        "checker c (input logic clk, input logic [1:0] a, input logic rst);\n",
        "  int x;\n",
        "  rand int r;\n",
        "  var logic v;\n",
        "  const word_t k = 1;\n",
        "  typedef logic [7:0] byte_t;\n",
        "  import p::*;\n",
        "  nettype logic nt;\n",
        "  event e;\n",
        "  function automatic int f(int y);\n",
        "    return y + 1;\n",
        "  endfunction : f\n",
        "  checker inner(input logic b);\n",
        "    int z;\n",
        "  endchecker : inner\n",
        "  sequence s1;\n",
        "    a[0] ##1 !a[0];\n",
        "  endsequence\n",
        "  property p1;\n",
        "    @(posedge clk) a[0] |=> a[1];\n",
        "  endproperty\n",
        "  let is_zero(w) = w == 0;\n",
        "  covergroup cg @(posedge clk);\n",
        "    cp: coverpoint a;\n",
        "  endgroup\n",
        "  genvar i;\n",
        "  default clocking cb @(posedge clk);\n",
        "    input a;\n",
        "  endclocking\n",
        "  default disable iff (rst);\n",
        "  a1 : assert property (@(posedge clk) a[0]) else $error(\"no\");\n",
        "  assert #0 (x == 0);\n",
        "  c1 : cover final (a[1]);\n",
        "  restrict property (@(posedge clk) a);\n",
        "  for (i = 0; i < 2; i++) begin : g\n",
        "    int t;\n",
        "  end\n",
        "  if (a[1]) begin : h\n",
        "    bit u;\n",
        "  end\n",
        "  case (a) 2'b01: begin : k int w; end endcase\n",
        "  generate\n",
        "    int q;\n",
        "  endgenerate\n",
        "  $warning(\"in checker\");\n",
        "endchecker : c\n",
    ));
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    let items: Vec<ast::CheckerItem> = checker.items().collect();
    assert_eq!(
        checker_item_words(&items),
        [
            "data",
            "data",
            "data",
            "data",
            "typedef",
            "import",
            "nettype",
            "data",
            "function",
            "checker",
            "sequence",
            "property",
            "let",
            "covergroup",
            "genvar",
            "clocking",
            "default-disable",
            "assertion",
            "assertion",
            "assertion",
            "assertion",
            "generate",
            "generate",
            "generate",
            "generate",
            "task",
        ]
    );
    assert_eq!(items[0].text(), "int x;");
    let CheckerItemKind::Data(random) = &items[1].kind() else {
        panic!("`rand int r;` is not a data item");
    };
    assert!(random.is_rand());
    assert_eq!(random.names()[0].name(), Some("r"));
    let CheckerItemKind::Data(variable) = &items[2].kind() else {
        panic!("`var logic v;` is not a data item");
    };
    assert!(variable.is_var());
    assert!(!variable.is_rand());
    let CheckerItemKind::Data(constant) = &items[3].kind() else {
        panic!("`const word_t k = 1;` is not a data item");
    };
    assert!(constant.is_const());
    assert_eq!(constant.data_type().unwrap().text(), "word_t");
    assert!(matches!(&items[4].kind(), CheckerItemKind::Typedef(t) if t.name() == Some("byte_t")));
    assert!(matches!(&items[5].kind(), CheckerItemKind::Import(i) if i.text() == "import p::*;"));
    assert_eq!(items[6].text(), "nettype logic nt;");
    let CheckerItemKind::Data(event) = &items[7].kind() else {
        panic!("`event e;` is not a data item");
    };
    assert_eq!(event.type_keyword(), Some("event"));
    let CheckerItemKind::Function(function) = &items[8].kind() else {
        panic!("the function is not read");
    };
    assert_eq!(function.name(), Some("f"));
    assert!(
        matches!(&items[9].kind(), CheckerItemKind::Checker(c) if c.end_label() == Some("inner"))
    );
    assert!(matches!(&items[10].kind(), CheckerItemKind::Sequence(s) if s.spec().is_some()));
    assert!(matches!(&items[11].kind(), CheckerItemKind::Property(p) if p.spec().is_some()));
    assert_eq!(items[12].text(), "let is_zero(w) = w == 0;");
    assert!(
        matches!(&items[13].kind(), CheckerItemKind::Covergroup(g) if g.coverpoints().count() == 1)
    );
    assert_eq!(items[14].text(), "genvar i;");
    let CheckerItemKind::Clocking(clocking) = &items[15].kind() else {
        panic!("`default clocking` is not read");
    };
    assert!(clocking.is_default());
    let CheckerItemKind::DefaultDisable(disable) = &items[16].kind() else {
        panic!("`default disable iff` is not read");
    };
    assert_eq!(disable.condition().unwrap().text(), "rst");
    for (index, kind) in [
        (17, CONCURRENT_ASSERTION),
        (18, IMMEDIATE_ASSERTION),
        (19, IMMEDIATE_ASSERTION),
        (20, CONCURRENT_ASSERTION),
    ] {
        assert!(
            matches!(&items[index].kind(), CheckerItemKind::Assertion(node) if node.kind() == kind),
            "item {index} is not a {kind:?}: {}",
            items[index].text()
        );
    }
    for (index, kind) in [
        (21, GENERATE_FOR),
        (22, GENERATE_IF),
        (23, GENERATE_CASE),
        (24, GENERATE_REGION),
    ] {
        assert!(
            matches!(&items[index].kind(), CheckerItemKind::Generate(node) if node.kind() == kind),
            "item {index} is not a {kind:?}: {}",
            items[index].text()
        );
    }
    let CheckerItemKind::Task(task) = &items[25].kind() else {
        panic!("the elaboration system task is not read");
    };
    assert_eq!(task.name(), Some("$warning"));
}

#[test]
fn checker_processes_instances_assignments_and_empty_items_are_typed() {
    let parsed = ok(concat!(
        "checker c(input bit clk, input bit rst, input bit v);\n",
        "  bit x, y;\n",
        "  initial x = 0;\n",
        "  always_ff @(posedge clk) x <= v;\n",
        "  final $display(\"done\");\n",
        "  assign y = x;\n",
        "  child u(v);\n",
        "  pkg::child named[1:0][2:0](.a(v ##1 x), .ev(posedge clk));\n",
        "  default disable iff (rst) || !v;\n",
        "  (* keep *) ;\n",
        "  struct { rand bit field; } plain;\n",
        "  rand struct { bit field; } random;\n",
        "endchecker\n",
    ));
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    let items: Vec<_> = checker.items().collect();
    assert_eq!(
        checker_item_words(&items),
        [
            "data",
            "process",
            "process",
            "process",
            "assign",
            "instantiation",
            "instantiation",
            "default-disable",
            "empty",
            "data",
            "data",
        ]
    );
    for (item, kind) in items[1..4].iter().zip([INITIAL, ALWAYS, FINAL]) {
        assert!(matches!(item.kind(), CheckerItemKind::Process(process) if process.kind() == kind));
    }
    let CheckerItemKind::Instantiation(instantiation) = items[6].kind() else {
        panic!("expected a checker instance");
    };
    assert_eq!(
        instantiation
            .syntax()
            .descendant(SEQUENCE_EXPR)
            .unwrap()
            .text(),
        "v ##1 x"
    );
    assert_eq!(
        instantiation
            .syntax()
            .descendant(EVENT_EXPR)
            .unwrap()
            .text(),
        "posedge clk"
    );
    let CheckerItemKind::DefaultDisable(disable) = items[7].kind() else {
        panic!("expected a default disable condition");
    };
    assert_eq!(disable.condition().unwrap().text(), "(rst) || !v");
    for (item, rand) in items[9..].iter().zip([false, true]) {
        assert!(matches!(item.kind(), CheckerItemKind::Data(decl) if decl.is_rand() == rand));
    }
}

#[test]
fn checker_generate_constructs_keep_the_checker_item_grammar() {
    let source = concat!(
        "checker c;\n",
        "  generate\n",
        "    for (genvar i = 0; i < 2; i++) begin : loop_block\n",
        "      case (i)\n",
        "        0: if (1) yes_block: begin\n",
        "          $info(\"checking\");\n",
        "          rand bit x;\n",
        "        end else rand bit y;\n",
        "        1: rand bit z;\n",
        "        default: ;\n",
        "      endcase\n",
        "    end\n",
        "  endgenerate\n",
        "  bit done;\n",
        "endchecker\n",
    );
    let parsed = ok(source);
    let leaf_items: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::GenerateItem::cast)
        .filter_map(|item| match item.kind() {
            ast::GenerateKind::CheckerItem(item) => Some(item),
            _ => None,
        })
        .collect();
    assert_eq!(
        checker_item_words(&leaf_items),
        ["task", "data", "data", "data", "empty"]
    );
    for item in &leaf_items[1..4] {
        assert!(matches!(item.kind(), CheckerItemKind::Data(decl) if decl.is_rand()));
    }

    let invalid = source.replace("rand bit x;", "task f; endtask\n          rand bit x;");
    let parsed = round_trip(&invalid);
    assert_eq!(
        parsed.diagnostics().len(),
        1,
        "{}",
        parsed.render("test.sv")
    );
    assert!(parsed
        .render("test.sv")
        .contains("expected a checker item, found `task`"));
    assert!(parsed.syntax().descendant(TASK_DECL).is_some());
    assert!(parsed.syntax().descendants().filter_map(ast::CheckerItem::cast).any(|item| {
        matches!(item.kind(), CheckerItemKind::Data(decl) if decl.is_rand() && decl.names()[0].name() == Some("x"))
    }));
    assert_eq!(
        ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL))
            .unwrap()
            .items()
            .last()
            .unwrap()
            .text(),
        "bit done;"
    );
}

/// A parse that round-trips, diagnostics or not.
fn round_trip(source: &str) -> iapyx_syntax::Parse {
    let parsed = parse_systemverilog(source);
    assert_eq!(
        parsed.syntax().text(),
        source,
        "the tree does not round-trip"
    );
    parsed
}

#[test]
fn a_malformed_checker_is_reported_once_and_the_rest_is_parsed() {
    // A missing `;` after the header: the items still parse, one diagnostic.
    let parsed = round_trip(concat!(
        "checker c (input logic a)\n",
        "  int x;\n",
        "endchecker\n",
        "module top; int y; endmodule\n",
    ));
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:2:3: error: expected `;`, found `int`\n"
    );
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    assert_eq!(checker.items().count(), 1);
    let module = ast::ModuleDecl::cast(node(&parsed, MODULE_DECL)).unwrap();
    assert_eq!(module.items().count(), 1);

    // A missing `endchecker` ends the checker at the next description.
    let parsed = round_trip(concat!(
        "checker c (input logic a);\n",
        "  int x;\n",
        "module top; int y; endmodule\n",
    ));
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:3:1: error: expected `endchecker`, found `module`\n"
    );
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    assert_eq!(checker.items().count(), 1);
    let descriptions = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .descriptions()
        .count();
    assert_eq!(descriptions, 2);

    // In a module, the same at the module's own `endmodule`: one
    // diagnostic, and the module still closes.
    let parsed = round_trip(
        "module m;\n  checker c (input logic a);\n    int x;\n  endmodule\nmodule top; int y; endmodule\n",
    );
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:4:3: error: expected `endchecker`, found `endmodule`\n"
    );
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    assert_eq!(checker.items().count(), 1);
    let descriptions = ast::SourceFile::cast(parsed.syntax())
        .unwrap()
        .descriptions()
        .count();
    assert_eq!(descriptions, 2);

    // A port without a name is reported once, and the list goes on.
    let parsed =
        round_trip("checker c ((* keep *) input logic, output bit d = 1);\n  int x;\nendchecker\n");
    let rendered = parsed.render("test.sv");
    assert_eq!(
        rendered, "test.sv:1:34: error: expected a name\n",
        "{rendered}"
    );
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    assert_eq!(checker.items().count(), 1);
    assert_eq!(checker.ports().unwrap().ports().count(), 2);
    assert_eq!(
        checker
            .ports()
            .unwrap()
            .ports()
            .map(|port| port.name().map(str::to_owned))
            .collect::<Vec<_>>(),
        [None, Some("d".to_owned())]
    );

    let parsed = round_trip("checker c(input bit a,); bit x; endchecker");
    assert_eq!(
        parsed.diagnostics().len(),
        1,
        "{}",
        parsed.render("test.sv")
    );
    assert!(parsed
        .render("test.sv")
        .contains("expected a checker port after `,`"));
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    assert_eq!(checker.ports().unwrap().ports().count(), 1);
    assert_eq!(checker.items().next().unwrap().text(), "bit x;");

    // Two names in a port end the list at the second, as a module's port
    // list does; the diagnostic names the token.
    let parsed =
        round_trip("checker c (input logic a b, input logic d = 1);\n  int x;\nendchecker\n");
    let rendered = parsed.render("test.sv");
    assert!(
        rendered.starts_with("test.sv:1:26: error: expected `)`, found `b`\n"),
        "{rendered}"
    );

    // What a module's body admits and a checker does not is reported once
    // and skipped whole; the items after it are the checker's.
    for (item, expected, skipped) in [
        (
            "task automatic t(); int l; endtask\n",
            "found `task`",
            TASK_DECL,
        ),
        ("parameter int P = 1;\n", "found `parameter`", PARAM_DECL),
        ("wire w;\n", "found `wire`", NET_DECL),
        ("n #(1) u();\n", "found `n`", INSTANTIATION),
        (
            "randc bit r2;\n",
            "`randc` is invalid in a checker data declaration",
            VAR_DECL,
        ),
        ("class k; endclass\n", "found `class`", CLASS_DECL),
        ("modport m(input a);\n", "found `modport`", MODPORT_DECL),
        ("$display(\"x\");\n", "found `$display`", TASK_ENABLE),
        (
            "extern function int f(int x);\n",
            "found `extern`",
            FUNCTION_DECL,
        ),
        (
            "pure virtual function int g();\n",
            "found `pure`",
            FUNCTION_DECL,
        ),
        (
            "assert (x) else $error(\"e\");\n",
            "only a deferred immediate assertion",
            IMMEDIATE_ASSERTION,
        ),
    ] {
        let source = format!(
            "checker c (input logic a);\n  int x;\n  {item}  rand int r;\nendchecker\nmodule top; int y; endmodule\n"
        );
        let parsed = round_trip(&source);
        let rendered = parsed.render("test.sv");
        assert_eq!(parsed.diagnostics().len(), 1, "{item}{rendered}");
        assert!(rendered.contains(expected), "{item}{rendered}");
        assert_eq!(parsed.syntax().text(), source, "{item}");
        let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
        let items: Vec<ast::CheckerItem> = checker.items().collect();
        assert_eq!(items.len(), 3, "{item}");
        assert!(
            items[1].syntax().descendant(skipped).is_some(),
            "{item}: {}",
            items[1].text()
        );
        assert!(
            matches!(&items[2].kind(), CheckerItemKind::Data(d) if d.is_rand()),
            "{item}"
        );
    }

    // Truncated at the end of the file.
    let parsed = parse_systemverilog("checker c (input logic a);\n  int x;\n");
    assert_eq!(
        parsed.render("test.sv"),
        "test.sv:3:1: error: expected `endchecker`, found the end of the file\n"
    );
}

#[test]
fn deeply_nested_checkers_are_reported_not_a_crash() {
    let source = format!(
        "{}int x; {}",
        "checker c(input logic a); ".repeat(600),
        "endchecker ".repeat(600)
    );
    let parsed = parse_systemverilog(&source);
    assert!(!parsed.is_ok());
    assert_eq!(parsed.syntax().text(), source);
}

#[test]
fn a_checker_keeps_its_attributes_and_reads_as_an_identifier_in_verilog_2005() {
    let parsed = ok(concat!(
        "(* kind = \"chk\" *)\n",
        "checker c ((* keep *) input logic a);\n",
        "  (* note *) int x;\n",
        "  (* keep *) a1 : assert property (a);\n",
        "endchecker : c\n",
    ));
    let checker = ast::CheckerDecl::cast(node(&parsed, CHECKER_DECL)).unwrap();
    assert_eq!(
        checker.child(ATTRIBUTE).unwrap().text(),
        "(* kind = \"chk\" *)"
    );
    let port = checker.ports().unwrap().ports().next().unwrap();
    assert_eq!(
        port.syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* keep *)"
    );
    let items: Vec<ast::CheckerItem> = checker.items().collect();
    for item in &items {
        assert_eq!(
            item.syntax().child_node(ATTRIBUTE).unwrap().text(),
            "(* note *)".replace(
                "note",
                if item.text().contains("assert") {
                    "keep"
                } else {
                    "note"
                }
            ),
            "{}",
            item.text()
        );
    }
    // Read as Verilog-2005, the words are identifiers.
    assert_eq!(
        kinds("checker c; endchecker", Language::Verilog2005),
        [IDENT, IDENT, SEMI, IDENT]
    );
}

#[test]
fn task_and_function_ports_of_ieee_1800_keep_the_verilog_type_keywords() {
    // IEEE 1800-2017 keeps the `task_port_type` of IEEE 1364-2005 (A.2.7):
    // `integer`, `real`, `realtime` and `time` before the name of the port.
    // Verilator 5.050 compiles each form below with exit 0. Icarus Verilog
    // 13.0 (`-g2012`) reads them and reports only that the `output` and
    // `inout` ports of a function are not inputs: §13.4 lets a function's
    // ports take every direction, which the reference does not.
    fn type_of(port: &ast::TfPort) -> Option<String> {
        port.syntax()
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| matches!(token.kind(), KW_integer | KW_real | KW_realtime | KW_time))
            .map(|token| token.text().to_string())
    }
    fn described(ports: &[ast::TfPort]) -> Vec<(Option<&str>, Option<&str>, Option<String>)> {
        ports
            .iter()
            .map(|port| (port.direction(), port.name(), type_of(port)))
            .collect()
    }
    for ty in ["integer", "real", "realtime", "time"] {
        // A function and a task take all three directions (§13.4, §13.3),
        // in the header and in the body.
        let source = format!(
            "module m;\n  \
             function automatic int f(input {ty} a, output {ty} b, inout {ty} c);\n    \
             int i;\n    return a;\n  endfunction\n  \
             task t;\n    input {ty} a; output {ty} b; inout {ty} c;\n    begin end\n  endtask\n\
             endmodule\n"
        );
        let parsed = ok(&source);
        let texts = [
            format!("input {ty} a"),
            format!("output {ty} b"),
            format!("inout {ty} c"),
        ];
        let typed = Some(ty.to_string());
        let described_ports = [
            (Some("input"), Some("a"), typed.clone()),
            (Some("output"), Some("b"), typed.clone()),
            (Some("inout"), Some("c"), typed.clone()),
        ];

        let function = ast::FunctionDecl::cast(node(&parsed, FUNCTION_DECL)).unwrap();
        let ports: Vec<_> = function.ports().collect();
        assert_eq!(
            ports
                .iter()
                .map(|port| port.text().to_string())
                .collect::<Vec<_>>(),
            texts,
            "the function's header"
        );
        assert_eq!(described(&ports), described_ports);
        assert_eq!(function.items().count(), 1);
        assert_eq!(function.statements().count(), 1);

        let task = ast::TaskDecl::cast(node(&parsed, TASK_DECL)).unwrap();
        let ports: Vec<_> = task.ports().collect();
        assert_eq!(
            ports
                .iter()
                .map(|port| port.text().to_string())
                .collect::<Vec<_>>(),
            texts,
            "the task's body"
        );
        assert_eq!(described(&ports), described_ports);
        assert_eq!(task.items().count(), 3);
        assert_eq!(task.statements().count(), 1);
    }

    // A declaration of several names in a body: each name after the first
    // continues the direction and the type of the one before it.
    let parsed = ok(concat!(
        "module m;\n",
        "  task t;\n",
        "    input integer a, b;\n",
        "    output real y, z;\n",
        "    begin end\n",
        "  endtask\n",
        "endmodule\n",
    ));
    let task = ast::TaskDecl::cast(node(&parsed, TASK_DECL)).unwrap();
    let ports: Vec<_> = task.ports().collect();
    assert_eq!(
        ports
            .iter()
            .map(|port| port.text().to_string())
            .collect::<Vec<_>>(),
        ["input integer a", "b", "output real y", "z"]
    );
    assert_eq!(
        described(&ports),
        [
            (Some("input"), Some("a"), Some("integer".to_string())),
            (None, Some("b"), None),
            (Some("output"), Some("y"), Some("real".to_string())),
            (None, Some("z"), None)
        ]
    );
    assert_eq!(task.items().count(), 2);
    assert_eq!(task.statements().count(), 1);
}

/// Annex A.8.1 lets one select follow a concatenation and a multiple
/// concatenation, and none follows one that stands as an lvalue (A.8.3).
/// The select is a child of the node it follows, under another
/// concatenation too; a second is one diagnostic at its bracket, and is not
/// read into the tree; a select after an lvalue is left for the assignment
/// to report at its bracket. Verilator 5.054 reports a second select and a
/// select after an lvalue at the same brackets.
#[test]
fn a_concatenation_takes_one_select_and_an_lvalue_none() {
    let parsed = ok(concat!(
        "module m;\n",
        "  int a, b, c;\n",
        "  initial begin\n",
        "    a = {b, c}[9:2];\n",
        "    a = {2{b, c}}[6:3];\n",
        "    a = {2{{b, a}[3:0]}};\n",
        "    a = { {b, c}[3:0], 1'b1 };\n",
        "  end\n",
        "endmodule\n",
    ));
    let found = |text: &str, kind: SyntaxKind| -> SyntaxNode {
        parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == kind && node.text() == text)
            .unwrap_or_else(|| panic!("no {kind:?} with the text {text:?}"))
    };
    for (text, kind) in [("{b, c}[9:2]", CONCAT), ("{2{b, c}}[6:3]", REPLICATION)] {
        assert_eq!(found(text, kind).child_nodes(SELECT).count(), 1, "{text}");
    }
    let repeated = found("{2{{b, a}[3:0]}}", REPLICATION);
    let list = repeated.child_node(CONCAT).unwrap();
    assert!(list.child_node(SELECT).is_none());
    let operand = found("{b, a}[3:0]", CONCAT);
    assert!(list.descendants().any(|node| node == operand));
    assert!(operand.child_node(SELECT).is_some());
    let outer = found("{ {b, c}[3:0], 1'b1 }", CONCAT);
    let inner = found("{b, c}[3:0]", CONCAT);
    assert!(outer.descendants().any(|node| node == inner));
    assert_eq!(inner.child_nodes(SELECT).count(), 1);

    for (source, second) in [
        (
            "module m; int a, b, c; initial a = {b, c}[9:2][3]; endmodule",
            "[3];",
        ),
        (
            "module m; int a, b; initial a = {2{b}}[6:3][0]; endmodule",
            "[0];",
        ),
    ] {
        let parsed = parse_systemverilog(source);
        let rendered = parsed.render("test.sv");
        let diagnostics = parsed.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{source}\n{rendered}");
        assert_eq!(
            diagnostics[0].message, "a second select after a concatenation or a replication",
            "{source}"
        );
        let span = parsed.line_index().span(source, diagnostics[0].range.start);
        assert_eq!(
            (span.line, span.column),
            position(source, second),
            "{source}\n{rendered}"
        );
        assert_eq!(
            parsed
                .syntax()
                .descendants()
                .filter(|node| node.kind() == SELECT)
                .count(),
            1,
            "{source}\n{}",
            dump(&parsed.syntax())
        );
    }

    for (source, message) in [
        (
            "module m; int a, b, y; assign y = {2{a, b}[3:0]}; endmodule",
            "expected `}`, found `[`",
        ),
        (
            "module m; specparam D = 3; localparam N = $bits({2{D, D}[3:0]}); endmodule",
            "expected `}`, found `[`",
        ),
        (
            "module m; int a; initial a = '{2{4'hf}[1:0]}; endmodule",
            "expected `}`, found `[`",
        ),
        (
            "module m({a, b}[0]); input a, b; endmodule",
            "expected `)`, found `[`",
        ),
        (
            "module m; int a, b, c; assign {a, b}[3:0] = c; endmodule",
            "expected `=`, found `[`",
        ),
        (
            "module m; int a, b, c; initial {a, b}[3:0] = c; endmodule",
            "expected `;`, found `[`",
        ),
        (
            "module m; int a, b; initial {2{a}}[1] <= b; endmodule",
            "expected `;`, found `[`",
        ),
    ] {
        let parsed = parse_systemverilog(source);
        let rendered = parsed.render("test.sv");
        let column = position(source, "[").1;
        assert!(
            rendered.contains(&format!("test.sv:1:{column}: error: {message}")),
            "{source}\n{rendered}"
        );
        assert_eq!(
            parsed
                .syntax()
                .descendants()
                .filter(|node| node.kind() == SELECT)
                .count(),
            0,
            "{source}\n{}",
            dump(&parsed.syntax())
        );
    }
}

/// After the argument list of a call, IEEE 1800 reads a member of the
/// result of the call, `make().x`, a method called on it, `u.f(1).g()`, and
/// a select of it, `f()[3:0]` (Annex A.8.1). Each is a node whose first
/// child is the expression it applies to, the call or the suffix before
/// it, so a chain nests to the left: in `u.f(1).g()` the result of `u.f(1)`
/// is the receiver of `g()`. An attribute instance may stand before the
/// argument list of the method, as before that of any call (A.8.2), and a
/// `with` clause follows it (§7.12). IEEE 1364-2005 has none of these
/// readings: read as Verilog-2005, the `.` and the `[` are errors where
/// they stand. Verilator 5.054 lints the first program below without an
/// error and Icarus Verilog 13.0 reports a syntax error at each of its
/// forms.
#[test]
fn a_member_a_method_call_or_a_select_after_a_call() {
    let parsed = ok(concat!(
        "class D; int z[3]; function int g(input int a); g = a; endfunction endclass\n",
        "class C; int x; function D f(input int a); f = new; endfunction endclass\n",
        "function C make(); make = new; endfunction\n",
        "module top;\n",
        "  C u;\n",
        "  function int f(input int a); f = a; endfunction\n",
        "  wire [3:0] w = f(8'hA5)[3:0];\n",
        "  initial begin\n",
        "    $display(make().x);\n",
        "    $display(u.f(1).g(2));\n",
        "    $display(u.f(3).z[1]);\n",
        "    $display(u.f(5).g(6)[1]);\n",
        "    $display(f(8'hA5)[7:4]);\n",
        "    u.f(7).g(8);\n",
        "  end\n",
        "endmodule\n",
    ));
    // The first node of a kind under `parsed` whose text is `text`.
    fn found(parsed: &iapyx_syntax::Parse, text: &str, kind: SyntaxKind) -> SyntaxNode {
        parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == kind && node.text() == text)
            .unwrap_or_else(|| panic!("no {kind:?} with the text {text:?}"))
    }
    let call = |text: &str| ast::Call::cast(found(&parsed, text, CALL)).unwrap();

    // A member of the result of a call, which is not called: the call is
    // the receiver, and the member has no argument list.
    let member = ast::MemberExpr::cast(found(&parsed, "make().x", MEMBER_EXPR)).unwrap();
    let receiver = member.receiver().unwrap();
    assert_eq!(receiver.text(), "make()");
    assert!(matches!(receiver, Expr::Node(ExprKind::Call(_))));
    assert_eq!(call("make()").callee().unwrap().name(), Some("make"));
    assert_eq!(member.name(), Some("x"));
    assert!(member.args().is_none());

    // The result of `u.f(1)` is the receiver of `g()`: the call keeps its
    // callee and its argument, and the member keeps its name and its own
    // list.
    let member = ast::MemberExpr::cast(found(&parsed, "u.f(1).g(2)", MEMBER_EXPR)).unwrap();
    let receiver = call("u.f(1)");
    assert_eq!(member.receiver().unwrap().text(), "u.f(1)");
    assert_eq!(member.receiver().unwrap().node(), Some(receiver.syntax()));
    assert_eq!(
        receiver.callee().unwrap().segments().collect::<Vec<_>>(),
        ["u", "f"]
    );
    assert_eq!(receiver.args().unwrap().exprs().count(), 1);
    assert_eq!(member.name(), Some("g"));
    assert_eq!(member.args().unwrap().exprs().count(), 1);

    // A member is selected in its turn, and so is a method call.
    let select = ast::SelectExpr::cast(found(&parsed, "u.f(3).z[1]", SELECT_EXPR)).unwrap();
    assert_eq!(select.receiver().unwrap().text(), "u.f(3).z");
    assert_eq!(select.select().unwrap().text(), "[1]");
    let select = ast::SelectExpr::cast(found(&parsed, "u.f(5).g(6)[1]", SELECT_EXPR)).unwrap();
    assert_eq!(select.receiver().unwrap().text(), "u.f(5).g(6)");
    assert_eq!(select.select().unwrap().text(), "[1]");

    // A select of the result of a call, in an expression and in the
    // initializer of a net: its range stays a `SELECT` of two expressions.
    for text in ["f(8'hA5)[3:0]", "f(8'hA5)[7:4]"] {
        let select = ast::SelectExpr::cast(found(&parsed, text, SELECT_EXPR)).unwrap();
        assert_eq!(select.receiver().unwrap().text(), "f(8'hA5)");
        let range = select.select().unwrap();
        assert_eq!(range.child_nodes(EXPR).count(), 2, "{text}");
        assert_eq!(range.text(), &text["f(8'hA5)".len()..]);
    }

    // Called as a statement, the chain is what the statement enables.
    let statement = ast::TaskEnable::cast(found(&parsed, "u.f(7).g(8);", TASK_ENABLE)).unwrap();
    assert_eq!(
        statement.syntax().child_node(MEMBER_EXPR).unwrap().text(),
        "u.f(7).g(8)"
    );

    // A member named by a keyword, a `with` clause after a method called on
    // the result of a call, an attribute instance before the argument list
    // of that method, and a select of the result of a system call.
    let parsed = ok(concat!(
        "module top;\n",
        "  typedef int q_t[$];\n",
        "  function q_t bag(); bag = {1, 2}; endfunction\n",
        "  function int f(input int x); f = x; endfunction\n",
        "  int n;\n",
        "  initial begin\n",
        "    $display(bag().unique);\n",
        "    $display(bag().sum() with (item > 0));\n",
        "    $display(bag().sum() with (item > 0)[0]);\n",
        "    $display(f(1).f (* keep *) (2));\n",
        "    $display($clog2(n)[0]);\n",
        "  end\n",
        "endmodule\n",
    ));
    let keyword = ast::MemberExpr::cast(found(&parsed, "bag().unique", MEMBER_EXPR)).unwrap();
    assert_eq!(keyword.name(), Some("unique"));
    assert_eq!(
        keyword
            .syntax()
            .child_node(PATH_NAME)
            .unwrap()
            .first_token()
            .unwrap()
            .kind(),
        KW_unique
    );
    let with =
        ast::MemberExpr::cast(found(&parsed, "bag().sum() with (item > 0)", MEMBER_EXPR)).unwrap();
    assert_eq!(with.name(), Some("sum"));
    assert!(with.args().is_some());
    assert!(with.syntax().child_node(WITH_CLAUSE).is_some());
    // The chain goes on after the `with` clause.
    let after = ast::SelectExpr::cast(found(
        &parsed,
        "bag().sum() with (item > 0)[0]",
        SELECT_EXPR,
    ))
    .unwrap();
    assert_eq!(
        after.receiver().unwrap().text(),
        "bag().sum() with (item > 0)"
    );
    assert_eq!(after.select().unwrap().text(), "[0]");
    let attributed =
        ast::MemberExpr::cast(found(&parsed, "f(1).f (* keep *) (2)", MEMBER_EXPR)).unwrap();
    assert_eq!(attributed.name(), Some("f"));
    assert_eq!(attributed.args().unwrap().exprs().count(), 1);
    assert_eq!(
        attributed.syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* keep *)"
    );
    let system = ast::SelectExpr::cast(found(&parsed, "$clog2(n)[0]", SELECT_EXPR)).unwrap();
    let receiver = ast::Call::cast(system.receiver().unwrap().node().unwrap().clone()).unwrap();
    assert!(receiver.callee().unwrap().is_system());
    assert_eq!(system.select().unwrap().text(), "[0]");

    // A repetition of a sequence is not a select: `f(1)[*2]` repeats the call.
    let parsed = ok(concat!(
        "module top;\n",
        "  logic clk;\n",
        "  function int f(input int x); f = x; endfunction\n",
        "  assert property (@(posedge clk) f(1)[*2]);\n",
        "endmodule\n",
    ));
    assert!(parsed
        .syntax()
        .descendants()
        .all(|node| node.kind() != SELECT_EXPR));
    assert_eq!(
        parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == SEQUENCE_REPEAT)
            .count(),
        1
    );

    // A method called on the result of a call is a sequence match item, as
    // a call is; a select of the result is none.
    let parsed = ok(concat!(
        "module m(input clk, a);\n",
        "  function void f(input int x); endfunction\n",
        "  sequence s; first_match(a, f(1).f(2)); endsequence\n",
        "  assert property (@(posedge clk) s);\n",
        "endmodule\n",
    ));
    let sequence = ast::SequenceDecl::cast(node(&parsed, SEQUENCE_DECL)).unwrap();
    let expression = sequence.spec().unwrap().expression().unwrap();
    let Expr::Node(ExprKind::FirstMatch(first)) = expression else {
        panic!("expected a first_match in {}", expression.text());
    };
    let items = first.sequence_match_items().collect::<Vec<_>>();
    let [ast::SequenceMatchItem::Member(member)] = items.as_slice() else {
        panic!("expected one member call among the match items");
    };
    assert_eq!(member.receiver().unwrap().text(), "f(1)");
    assert_eq!(member.name(), Some("f"));
    assert_eq!(member.args().unwrap().exprs().count(), 1);
    let source = concat!(
        "module m(input clk, a);\n",
        "  function void f(input int x); endfunction\n",
        "  sequence s; first_match(a, f(1)[0]); endsequence\n",
        "  assert property (@(posedge clk) s);\n",
        "endmodule\n",
    );
    let parsed = round_trip(source);
    assert!(
        parsed
            .render("test.sv")
            .contains("error: expected a sequence match item"),
        "{}",
        parsed.render("test.sv")
    );

    // A `.` with no name after it is reported at what stands there, and
    // the tree round-trips.
    let source = "module top; initial $display(f(1).); endmodule\n";
    let parsed = round_trip(source);
    assert_eq!(
        parsed.render("test.sv"),
        format!(
            "test.sv:1:{}: error: expected a name\n",
            position(source, ".)").1 + 1
        )
    );

    // A suffix is read after an argument list that closed: the `[` an
    // argument left open is reported there and is no select of the result.
    let source = "module top; initial $display(f(1][0]); endmodule\n";
    let parsed = round_trip(source);
    assert_eq!(
        parsed.render("test.sv"),
        format!(
            "test.sv:1:{}: error: expected `)`, found `]`\n",
            position(source, "]").1
        ),
        "{}",
        dump(&parsed.syntax())
    );
    assert!(parsed
        .syntax()
        .descendants()
        .all(|node| node.kind() != SELECT_EXPR));

    // IEEE 1364-2005 has none of the readings: the `.` and the `[` after the
    // argument list are errors where they stand, and the tree holds no node
    // of the chain.
    for (source, at, message) in [
        (
            "module top; initial $display(make().x); endmodule",
            ".x",
            "expected `)`, found `.`",
        ),
        (
            "module top; initial $display(u.f(1).g()); endmodule",
            ".g",
            "expected `)`, found `.`",
        ),
        (
            "module top; wire w = f()[3:0]; endmodule",
            "[3:0]",
            "expected `;`, found `[`",
        ),
    ] {
        let verilog = parse(source);
        let rendered = verilog.render("test.sv");
        let column = position(source, at).1;
        assert!(
            rendered.starts_with(&format!("test.sv:1:{column}: error: {message}")),
            "{source}\n{rendered}"
        );
        assert!(verilog
            .syntax()
            .descendants()
            .all(|node| { !matches!(node.kind(), MEMBER_EXPR | SELECT_EXPR) }));
        ok(source);
    }
}

#[test]
fn a_method_after_a_root_qualified_call_takes_its_own_attribute() {
    let parsed = ok(concat!(
        "class C; function int g(); return 1; endfunction endclass\n",
        "module top; function C make(); make = new; endfunction\n",
        "  int out; initial out = $root.top.make().g (* keep *) (); endmodule",
    ));
    let member = ast::MemberExpr::cast(node(&parsed, MEMBER_EXPR)).unwrap();
    assert_eq!(member.receiver().unwrap().text(), "$root.top.make()");
    assert_eq!(member.name(), Some("g"));
    assert_eq!(
        member.syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* keep *)"
    );
    assert_eq!(member.args().unwrap().syntax().text(), "()");
}

#[test]
fn a_bracket_with_clause_belongs_to_the_stream_expression() {
    let parsed = ok(
        "module m; initial out = {>>{make().a with [0:1], f() with [2], a with [3]}}; endmodule",
    );
    let stream = ast::StreamConcat::cast(node(&parsed, STREAM_CONCAT)).unwrap();
    let mut parts = stream.expressions();
    for (kind, value, range) in [
        (MEMBER_EXPR, "make().a", "[0:1]"),
        (CALL, "f()", "[2]"),
        (PATH_EXPR, "a", "[3]"),
    ] {
        let expr = parts.next().unwrap();
        assert_eq!(expr.child_node(kind).unwrap().text(), value);
        let clause = parts.next().unwrap();
        assert_eq!(clause.kind(), WITH_CLAUSE);
        assert_eq!(clause.child_node(SELECT).unwrap().text(), range);
    }
    assert!(parts.next().is_none());

    for value in ["make().g()", "f()", "a"] {
        let source = format!("module m; initial out = {value} with [0:1]; endmodule");
        let parsed = round_trip(&source);
        assert!(parsed.render("test.sv").starts_with(&format!(
            "test.sv:1:{}: error: expected `;`, found `with`",
            position(&source, "with").1
        )));
    }
}

#[test]
fn commas_separate_declaration_items_and_for_initializer_declarations() {
    let parsed = ok("module t; int a, b = 1; wire x, y[0:1]; endmodule");
    let items: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::DeclItem::cast)
        .collect();
    let names: Vec<_> = items.iter().map(|item| item.name().unwrap()).collect();
    assert_eq!(names, ["a", "b", "x", "y"]);
    assert_eq!(items[1].value().unwrap().text(), "1");
    assert_eq!(items[3].dimensions().next().unwrap().text(), "[0:1]");

    for (init, expected) in [("int i = 0, j = 1", 1), ("int i = 0, bit j = 1", 2)] {
        let parsed = ok(&format!(
            "module t; initial for ({init}; i < 2; i++) ; endmodule"
        ));
        let spec = node(&parsed, FOR_SPEC);
        assert_eq!(spec.child_nodes(VAR_DECL).count(), expected, "{init}");
        let items: Vec<_> = spec.descendants().filter_map(ast::DeclItem::cast).collect();
        assert_eq!(
            items.iter().map(AstNode::text).collect::<Vec<_>>(),
            ["i = 0", "j = 1"]
        );
    }
}

#[test]
fn for_step_calls_are_confined_to_procedural_systemverilog_steps() {
    let parsed = ok(r#"module top;
        initial for (;; f, $random, p::f(1, 2), $unit::f(), (obj).m(), get().m(), a[i].m()) ;
    endmodule"#);
    let steps: Vec<_> = node(&parsed, FOR_SPEC)
        .children()
        .map(|child| child.kind())
        .collect();
    assert_eq!(
        steps,
        [CALL, CALL, CALL, CALL, MEMBER_EXPR, MEMBER_EXPR, CALL]
    );

    for (lang, statement) in [
        (Language::Verilog2005, "initial for (i=0; i<3; step()) ;"),
        (Language::SystemVerilog, "initial for (step(); i<3; i++) ;"),
        (
            Language::SystemVerilog,
            "for (genvar i=0; i<3; step()) begin : g end",
        ),
        (
            Language::SystemVerilog,
            "initial for (i=0; i<3; step() + 1) ;",
        ),
        (
            Language::SystemVerilog,
            "initial for (i=0; i<3; step()[0]) ;",
        ),
        (Language::SystemVerilog, "initial for (i=0; i<3; i[0]) ;"),
        (
            Language::SystemVerilog,
            "initial for (i=0; i<3; step()++) ;",
        ),
        (Language::SystemVerilog, "initial for (i=0; i<3; 1) ;"),
        (Language::SystemVerilog, "initial for (i=0; i<3; (i + 1)) ;"),
        (Language::SystemVerilog, "initial for (i=0; i<3; step(),) ;"),
    ] {
        let source = format!("module top; integer i; {statement} endmodule");
        let parsed = lang.parse(&source);
        assert!(!parsed.is_ok(), "{statement}");
    }
}

/// A `for` step takes a method call on a typed assignment pattern (IEEE
/// 1800-2017 A.6.8, A.8.2) and a write to one (A.8.5). The pattern alone is
/// neither, and a member or a select of one is no variable.
#[test]
fn a_for_step_tells_a_call_on_a_typed_pattern_from_a_write_to_one() {
    for (step, kind) in [
        ("type(q)'{4, 5}.size()", MEMBER_EXPR),
        ("row_t'{4, 5}.sum()", MEMBER_EXPR),
        ("row_t'{4, 5}.sum", MEMBER_EXPR),
        ("row_t'{4, 5}.sum() with (item)", MEMBER_EXPR),
        ("row_t'{a, b}[0].m()", MEMBER_EXPR),
        ("pkg::row_t'{4, 5}.sum()", MEMBER_EXPR),
        ("$unit::row_t'{4, 5}.sum()", MEMBER_EXPR),
        ("C#(int)::row_t'{4, 5}.sum()", MEMBER_EXPR),
        ("row_t'{a, b} = c", BLOCKING_ASSIGN),
        ("$unit::row_t'{a, b} = c", BLOCKING_ASSIGN),
        ("type(c)'{a, b} = c", BLOCKING_ASSIGN),
        ("'{a, b} = c", BLOCKING_ASSIGN),
    ] {
        for (steps, kinds) in [
            (step.to_owned(), vec![kind]),
            (
                format!("a++, {step}, f()"),
                vec![BLOCKING_ASSIGN, kind, CALL],
            ),
        ] {
            let source = format!("module m; initial for (; a < 3; {steps}) ; endmodule");
            let parsed = ok(&source);
            let found: Vec<_> = node(&parsed, FOR_SPEC)
                .children()
                .skip(1)
                .map(|child| child.kind())
                .collect();
            assert_eq!(found, kinds, "{source}");
        }
    }
    for (step, at) in [
        ("row_t'{a, b}", "row_t"),
        ("'{a, b}", ")"),
        ("row_t'{a, b}[0]", "row_t"),
        ("row_t'{a, b}[0] = 1", "row_t"),
        ("row_t'{a, b}.x = 1", "row_t"),
        ("row_t'{a, b}.x[0] = 1", "row_t"),
        ("row_t'{a, b}.sum() = 1", "row_t"),
        ("'{a, b}.size()", "."),
    ] {
        let source = format!("module m; initial for (; a < 3; {step}) ; endmodule");
        let parsed = round_trip(&source);
        let first = parsed
            .diagnostics()
            .first()
            .unwrap_or_else(|| panic!("{source}"));
        assert_eq!(parsed.syntax().text_at(first.range), at, "{source}");
    }
}

/// A name a `for` header declares, with its initializer.
type HeaderName = (String, Option<String>);

/// A declaration of a `for` header: the text before its first name, which
/// is its `var` and its type, and its names.
type HeaderDeclaration = (String, Vec<HeaderName>);

/// The declarations of the first clause of a `for` header, in order: the
/// text of each before its first name, which is its `var` and its type, and
/// each name with its initializer. A declaration is a child of the header,
/// so one read inside another, or inside an error node, is not listed.
fn header_declarations(spec: &SyntaxNode) -> Vec<HeaderDeclaration> {
    spec.child_nodes(VAR_DECL)
        .map(|node| {
            let text = node.text();
            let first = node.child_node(DECL_ITEM).unwrap();
            let offset = first.text_range().as_usize().0 - node.text_range().as_usize().0;
            let decl = ast::VarDecl::cast(node.clone()).unwrap();
            let names = decl
                .names()
                .iter()
                .map(|item| {
                    (
                        item.name().unwrap().to_owned(),
                        item.value().map(|value| value.text().to_owned()),
                    )
                })
                .collect();
            (text[..offset].trim_end().to_owned(), names)
        })
        .collect()
}

/// A name with its initializer, as [`header_declarations`] gives it.
fn initialized(name: &str, value: &str) -> HeaderName {
    (name.to_owned(), Some(value.to_owned()))
}

/// The header of a `for` holds several declarations, each with a type of
/// its own (IEEE 1800-2017 §12.7.1, Annex A.6.8 `for_initialization`,
/// `for_variable_declaration`). After a comma, a data type of A.2.2.1 with
/// the declared name after it starts the next declaration, with `var` or
/// without it, and a name alone goes on with the declaration before it. A
/// type that is a name was read as the next variable of the declaration
/// before it, and the declared name after it was a syntax error (#1510).
#[test]
fn a_for_header_declares_with_a_type_of_its_own_after_a_comma() {
    let parsed = ok(concat!(
        "module t;\n",
        "  typedef int row_t[2];\n",
        "  typedef byte b_t;\n",
        "  initial begin\n",
        "    for (int i = 0, b_t k = 2; i < 2; i++) $display(\"%0d %0d\", i, k);\n",
        "    for (int i = 0, row_t r = '{1, 2}; i < 1; i++) $display(\"%0d %0d\", r[0], r[1]);\n",
        "  end\n",
        "endmodule\n",
    ));
    let headers: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == FOR_SPEC)
        .map(|spec| header_declarations(&spec))
        .collect();
    assert_eq!(
        headers,
        [
            [
                ("int".to_owned(), vec![initialized("i", "0")]),
                ("b_t".to_owned(), vec![initialized("k", "2")]),
            ],
            // The comma of the pattern stays in the initializer.
            [
                ("int".to_owned(), vec![initialized("i", "0")]),
                ("row_t".to_owned(), vec![initialized("r", "'{1, 2}")]),
            ],
        ]
    );

    // Each form of a data type, after a comma and as the first declaration,
    // keeps its whole type, its name and its initializer. The last four
    // were read before: `var` or a type that is one keyword opened the
    // next declaration, and a name its first.
    for (declaration, ty, value) in [
        ("b_t k = 2", "b_t", "2"),
        ("row_t k = '{1, 2}", "row_t", "'{1, 2}"),
        ("pkg::t k = 2", "pkg::t", "2"),
        ("C#(int)::t k = 2", "C#(int)::t", "2"),
        ("pkg::C#(int, 4)::t k = 2", "pkg::C#(int, 4)::t", "2"),
        ("$unit::b_t k = 2", "$unit::b_t", "2"),
        ("type(seed) k = 2", "type(seed)", "2"),
        ("b_t [3:0] k = 2", "b_t [3:0]", "2"),
        ("\\b_t k = 2", "\\b_t", "2"),
        (
            "struct packed { bit a, b; } k = '{1, 0}",
            "struct packed { bit a, b; }",
            "'{1, 0}",
        ),
        (
            "union packed { bit a; bit b; } k = 1",
            "union packed { bit a; bit b; }",
            "1",
        ),
        ("enum { A, B } k = B", "enum { A, B }", "B"),
        ("virtual bus k = null", "virtual bus", "null"),
        ("var b_t k = 2", "var b_t", "2"),
        ("var type(seed) k = 2", "var type(seed)", "2"),
        ("bit c = 1", "bit", "1"),
        ("logic signed [3:0] k = 2", "logic signed [3:0]", "2"),
    ] {
        let name = declaration[ty.len()..].split_whitespace().next().unwrap();
        let this = (ty.to_owned(), vec![initialized(name, value)]);
        let int = ("int".to_owned(), vec![initialized("i", "0")]);

        let source =
            format!("module m; initial for (int i = 0, {declaration}; i < 2; i++) ; endmodule");
        let parsed = ok(&source);
        let spec = node(&parsed, FOR_SPEC);
        assert_eq!(
            header_declarations(&spec),
            [int.clone(), this.clone()],
            "{source}"
        );
        // The comma between two declarations stands between their nodes,
        // and the comma inside a type or an initializer inside its own.
        let between: Vec<_> = spec
            .children_with_tokens()
            .take_while(|element| element.kind() != SEMI)
            .filter(|element| !element.kind().is_trivia())
            .map(|element| element.kind())
            .collect();
        assert_eq!(between, [VAR_DECL, COMMA, VAR_DECL], "{source}");

        let source =
            format!("module m; initial for ({declaration}, int i = 0; i < 2; i++) ; endmodule");
        let parsed = ok(&source);
        assert_eq!(
            header_declarations(&node(&parsed, FOR_SPEC)),
            [this, int],
            "{source}"
        );
    }
}

/// A name after a comma goes on with the declaration before it, and a type
/// with its name starts the next: `int i = 0, j = 1, b_t k = 2, m = 3, bit
/// c = 1` is three declarations of two, two and one variables (IEEE
/// 1800-2017 Annex A.6.8 `for_variable_declaration`).
#[test]
fn a_for_header_groups_its_variables_by_the_type_before_them() {
    let parsed = ok(concat!(
        "module m;\n",
        "  initial for (int i = 0, j = 1, b_t k = 2, m = 3, bit c = 1; i < 1; i++) ;\n",
        "endmodule\n",
    ));
    assert_eq!(
        header_declarations(&node(&parsed, FOR_SPEC)),
        [
            (
                "int".to_owned(),
                vec![initialized("i", "0"), initialized("j", "1")]
            ),
            (
                "b_t".to_owned(),
                vec![initialized("k", "2"), initialized("m", "3")]
            ),
            ("bit".to_owned(), vec![initialized("c", "1")]),
        ]
    );

    let parsed = ok("module m; initial for (var int i = 0, var b_t k = 2; i < 2; i++) ; endmodule");
    assert_eq!(
        header_declarations(&node(&parsed, FOR_SPEC)),
        [
            ("var int".to_owned(), vec![initialized("i", "0")]),
            ("var b_t".to_owned(), vec![initialized("k", "2")]),
        ]
    );

    // A header that assigns is as it was: each assignment a child of the
    // header, and no declaration.
    let parsed =
        ok("module m; initial for (i = 0, j = 1, a[0] = 2, p::v = 3; i < 2; i++) ; endmodule");
    let spec = node(&parsed, FOR_SPEC);
    assert!(header_declarations(&spec).is_empty());
    let assigned: Vec<_> = spec
        .child_nodes(BLOCKING_ASSIGN)
        .map(|assign| assign.text().to_owned())
        .collect();
    assert_eq!(assigned, ["i = 0", "j = 1", "a[0] = 2", "p::v = 3", "i++"]);
}

/// A variable of a `for` header is `variable_identifier = expression` (IEEE
/// 1800-2017 §12.7.1, Annex A.6.8 `for_variable_declaration`). Each name
/// without its initializer is one error, at the name, in the first
/// declaration and in a later one, for the first name of a type and for one
/// that goes on with it. The parser reports it wherever the loop stands,
/// because only some loops are lowered. The names after it, their types and
/// the rest of the header are read in their places.
#[test]
fn a_name_without_an_initializer_in_a_for_header_is_one_error() {
    let missing = |name: &str| (name.to_owned(), None);
    // The header, the text from each name reported, and the declarations.
    for (header, at, declarations) in [
        ("int i", vec!["i;"], vec![("int", vec![missing("i")])]),
        (
            "var b_t k",
            vec!["k;"],
            vec![("var b_t", vec![missing("k")])],
        ),
        (
            "int i = 0, j",
            vec!["j;"],
            vec![("int", vec![initialized("i", "0"), missing("j")])],
        ),
        (
            "int i = 0, b_t k",
            vec!["k;"],
            vec![
                ("int", vec![initialized("i", "0")]),
                ("b_t", vec![missing("k")]),
            ],
        ),
        (
            "int i = 0, b_t k = 2, m",
            vec!["m;"],
            vec![
                ("int", vec![initialized("i", "0")]),
                ("b_t", vec![initialized("k", "2"), missing("m")]),
            ],
        ),
        (
            "int i = 0, b_t k, m = 3",
            vec!["k, m"],
            vec![
                ("int", vec![initialized("i", "0")]),
                ("b_t", vec![missing("k"), initialized("m", "3")]),
            ],
        ),
        // Each name has its own error.
        (
            "int i, b_t k, m = 3, n, var bit c",
            vec!["i, b_t", "k, m", "n, var", "c;"],
            vec![
                ("int", vec![missing("i")]),
                (
                    "b_t",
                    vec![missing("k"), initialized("m", "3"), missing("n")],
                ),
                ("var bit", vec![missing("c")]),
            ],
        ),
    ] {
        let source = format!("module top; initial for ({header}; i < 2; i++) j = k; endmodule");
        let parsed = round_trip(&source);
        let wanted: String = at
            .iter()
            .map(|at| {
                format!(
                    "test.sv:1:{}: error: a variable declared in a `for` header requires an \
                     initializer (IEEE 1800 §12.7.1)\n",
                    position(&source, at).1
                )
            })
            .collect();
        assert_eq!(parsed.render("test.sv"), wanted, "{source}");
        let spec = node(&parsed, FOR_SPEC);
        let declarations: Vec<_> = declarations
            .into_iter()
            .map(|(ty, names)| (ty.to_owned(), names))
            .collect();
        assert_eq!(header_declarations(&spec), declarations, "{source}");
        let kinds: Vec<_> = spec.children().map(|child| child.kind()).collect();
        assert_eq!(
            kinds[kinds.len() - 2..],
            [EXPR, BLOCKING_ASSIGN],
            "{source}"
        );
        let r#for = ast::ForStmt::cast(node(&parsed, FOR_STMT)).unwrap();
        assert_eq!(r#for.body().unwrap().text(), "j = k;", "{source}");
    }

    // One error for a name that is wrong in another way too, and one for a
    // declaration that follows an assignment. What is wrong after the `,`
    // or the `;` is an error of its own.
    for (header, errors) in [
        (
            "int k[2], m; i < 2; i++",
            vec![("[2]", "takes no dimension"), ("m;", "an initializer")],
        ),
        ("int k = ; i < 2; i++", vec![("; i <", "")]),
        (
            "i = 0, b_t k, m; i < 2; i++",
            vec![("b_t", "a declaration cannot follow an assignment")],
        ),
        (
            "int k; i < ; i++",
            vec![("k;", "an initializer"), ("; i++", "")],
        ),
    ] {
        let source = format!("module top; initial for ({header}) ; endmodule");
        let parsed = round_trip(&source);
        let rendered = parsed.render("test.sv");
        let lines: Vec<_> = rendered.lines().collect();
        assert_eq!(lines.len(), errors.len(), "{source}\n{rendered}");
        for (line, (at, message)) in lines.iter().zip(errors) {
            let place = format!("test.sv:1:{}: error: ", position(&source, at).1);
            assert!(
                line.starts_with(&place) && line.contains(message),
                "{source}\n{rendered}"
            );
        }
    }

    // Where the grammar makes the initializer optional it still is.
    ok(concat!(
        "module m; b_t k, n = 1; int i;\n",
        "  initial begin b_t k, n = 1; automatic int j, l = 2; for (; i < 2; i++) ; end\n",
        "  function automatic int f(); b_t k, n; return k; endfunction\n",
        "endmodule\n",
    ));
}

/// The initialization of a `for` header either assigns or declares (IEEE
/// 1800-2017 Annex A.6.8 `for_initialization`): a declaration after an
/// assignment is one error where the declaration starts, and the rest of
/// the header is read. The declaration is an error node, so that nothing
/// reads it as a declaration of the loop.
#[test]
fn a_declaration_after_an_assignment_in_a_for_header_is_one_error() {
    for declaration in [
        "b_t k = 2",
        "int k = 2",
        "var int k = 2",
        "pkg::t k = 2",
        "type(i) k = 2",
        "b_t k = 2, m = 3",
        "b_t k = 2, bit c = 1",
    ] {
        let source =
            format!("module m; initial for (i = 0, {declaration}; i < 2; i++) j = k; endmodule");
        let parsed = round_trip(&source);
        assert_eq!(
            parsed.render("test.sv"),
            format!(
                "test.sv:1:{}: error: a declaration cannot follow an assignment in the \
                 initialization of a `for` header (IEEE 1800 Annex A.6.8)\n",
                position(&source, declaration).1
            ),
            "{source}"
        );
        let spec = node(&parsed, FOR_SPEC);
        assert!(header_declarations(&spec).is_empty(), "{source}");
        let kinds: Vec<_> = spec.children().map(|child| child.kind()).collect();
        assert_eq!(kinds[0], BLOCKING_ASSIGN, "{source}");
        assert_eq!(kinds[1], ERROR, "{source}");
        assert_eq!(
            spec.children()
                .filter(|child| child.kind() == ERROR)
                .map(|child| child.text().to_owned())
                .collect::<Vec<_>>()
                .join(", "),
            declaration,
            "{source}"
        );
        // The condition, the step and the body are read in their places.
        assert_eq!(
            kinds[kinds.len() - 2..],
            [EXPR, BLOCKING_ASSIGN],
            "{source}"
        );
        let r#for = ast::ForStmt::cast(node(&parsed, FOR_STMT)).unwrap();
        assert_eq!(r#for.body().unwrap().text(), "j = k;", "{source}");
    }
}

/// A variable of a `for` header is `variable_identifier = expression` (IEEE
/// 1800-2017 Annex A.6.8 `for_variable_declaration`), with no dimension
/// after the name, in the first declaration and in a later one, for the
/// first name of a type and for one that goes on with it. Each name with
/// dimensions is one error, at its first `[`. The variable, its initializer
/// and the rest of the header are still read.
#[test]
fn a_dimension_after_a_name_in_a_for_header_is_one_error() {
    // The `[` of each name reported, by the text from it, and the
    // declarations read.
    let int = |names: &[(&str, &str)]| {
        let names: Vec<_> = names.iter().map(|(n, v)| initialized(n, v)).collect();
        ("int".to_owned(), names)
    };
    let b_t = |names: &[(&str, &str)]| ("b_t".to_owned(), int(names).1);
    for (header, at, declarations) in [
        ("int k[2] = src", vec!["[2]"], vec![int(&[("k", "src")])]),
        ("b_t k[2] = src", vec!["[2]"], vec![b_t(&[("k", "src")])]),
        (
            "int i = 0, b_t k[2] = src",
            vec!["[2]"],
            vec![int(&[("i", "0")]), b_t(&[("k", "src")])],
        ),
        (
            "int i = 0, j [2] = '{1, 2}",
            vec!["[2]"],
            vec![int(&[("i", "0"), ("j", "'{1, 2}")])],
        ),
        (
            "int i = 0, b_t k = 1, m[2] = src",
            vec!["[2]"],
            vec![int(&[("i", "0")]), b_t(&[("k", "1"), ("m", "src")])],
        ),
        (
            "int i = 0, var b_t k[2] = src",
            vec!["[2]"],
            vec![
                int(&[("i", "0")]),
                ("var b_t".to_owned(), vec![initialized("k", "src")]),
            ],
        ),
        // Several dimensions of one name are one error, and each name has
        // its own.
        (
            "int j[2][a[0]:0] = x, b_t k[] = y, m = 3, n[$] = z",
            vec!["[2][", "[] =", "[$]"],
            vec![
                int(&[("j", "x")]),
                b_t(&[("k", "y"), ("m", "3"), ("n", "z")]),
            ],
        ),
        // A dimension that is itself wrong is no second error.
        (
            "int j[2 = x, b_t k = 2",
            vec!["[2 ="],
            vec![int(&[("j", "x")]), b_t(&[("k", "2")])],
        ),
    ] {
        let source = format!("module m; initial for ({header}; i < 2; i++) j = k; endmodule");
        let parsed = round_trip(&source);
        let wanted: String = at
            .iter()
            .map(|at| {
                format!(
                    "test.sv:1:{}: error: a variable declared in a `for` header takes no \
                     dimension after its name (IEEE 1800 Annex A.6.8)\n",
                    position(&source, at).1
                )
            })
            .collect();
        assert_eq!(parsed.render("test.sv"), wanted, "{source}");
        let spec = node(&parsed, FOR_SPEC);
        assert_eq!(header_declarations(&spec), declarations, "{source}");
        let kinds: Vec<_> = spec.children().map(|child| child.kind()).collect();
        assert_eq!(
            kinds[kinds.len() - 2..],
            [EXPR, BLOCKING_ASSIGN],
            "{source}"
        );
        let r#for = ast::ForStmt::cast(node(&parsed, FOR_STMT)).unwrap();
        assert_eq!(r#for.body().unwrap().text(), "j = k;", "{source}");
    }

    // After an assignment the declaration is the error, and its dimension no
    // second one.
    let source = "module m; initial for (i = 0, b_t k[2] = src; i < 2; i++) ; endmodule";
    let parsed = round_trip(source);
    assert_eq!(
        parsed.render("test.sv"),
        format!(
            "test.sv:1:{}: error: a declaration cannot follow an assignment in the \
             initialization of a `for` header (IEEE 1800 Annex A.6.8)\n",
            position(source, "b_t").1
        )
    );

    // Brackets that are not dimensions of a declared name: those of a type,
    // in a typedef or after its name, and the selects of a target, nested
    // and one after another. An ordinary declaration keeps its dimensions.
    for source in [
        "module m; typedef b_t row_t[2]; initial for (int i = 0, row_t k = src; i < 2; i++) ; endmodule",
        "module m; initial for (int i = 0, b_t [a[0]:0][1:0] k = 2, m = 3; i < 2; i++) ; endmodule",
        "module m; initial for (logic [3:0][1:0] k = 2; k < 2; k++) ; endmodule",
        "module m; initial for (i = 0, a[b[0]][c[d[1]]] = 2, a[1] = 3; i < 2; i++) ; endmodule",
        "module m; b_t k[2], n[a[0]:0][3]; int j[2] = '{1, 2}, l[]; endmodule",
        "module m; initial begin b_t k[2], n[a[0]:0][3]; int j[2] = '{1, 2}, l[]; end endmodule",
    ] {
        ok(source);
    }
}

/// A struct and a union have a member, an enum has a name and one after each
/// comma (IEEE 1800-2017 Annex A.2.2.1). The keyword alone is a forward declaration, which only a
/// `typedef` makes (§6.18, Annex A.2.1.3). Each malformed type is one error,
/// in the header of a `for`, after a comma and first, and in an ordinary
/// declaration, and what follows the type is read in its place.
#[test]
fn a_malformed_type_written_out_is_one_error() {
    let member = "expected a member in the braces of a struct or a union";
    let after_comma = "expected an enum name after `,`";
    // The type, the text from the token reported in `<type> k = 2`, and the
    // message.
    for (ty, at, message) in [
        ("struct", "k =", "expected `{`, found `k`"),
        ("struct packed", "k =", "expected `{`, found `k`"),
        ("union packed signed", "k =", "expected `{`, found `k`"),
        ("enum", "k =", "expected `{`, found `k`"),
        ("enum b_t", "k =", "expected `{`, found `k`"),
        ("enum logic [1:0]", "k =", "expected `{`, found `k`"),
        ("struct packed {}", "} k", member),
        ("union {}", "} k", member),
        ("enum {}", "} k", "expected a name in the braces of an enum"),
        ("enum {A, B, C,}", "} k", after_comma),
        ("enum bit [1:0] {A = 1,}", "} k", after_comma),
        (
            "union packed tagged {byte b;}",
            "tagged",
            "expected `{`, found `tagged`",
        ),
        (
            "struct packed packed {byte b;}",
            "packed {",
            "expected `{`, found `packed`",
        ),
    ] {
        for source in [
            format!(
                "module m; initial for (int i = 0, {ty} k = 2; i < 2; i++) ; wire w; endmodule"
            ),
            format!(
                "module m; initial for ({ty} k = 2, int i = 0; i < 2; i++) ; wire w; endmodule"
            ),
            format!("module m; {ty} k = 2; wire w; endmodule"),
            format!("module m; initial begin {ty} k = 2; n = 1; end endmodule"),
        ] {
            assert_eq!(
                round_trip(&source).render("test.sv"),
                format!("test.sv:1:{}: error: {message}\n", position(&source, at).1),
                "{source}"
            );
        }
    }
    for (declaration, at, message) in [
        ("typedef struct packed t;", "t;", "expected `{`, found `t`"),
        ("typedef enum logic t;", "t;", "expected `{`, found `t`"),
        ("typedef struct {} t;", "} t", member),
        ("typedef enum {A,} t;", "} t", after_comma),
    ] {
        let source = format!("module m; {declaration} wire w; endmodule");
        assert_eq!(
            round_trip(&source).render("test.sv"),
            format!("test.sv:1:{}: error: {message}\n", position(&source, at).1),
            "{source}"
        );
    }

    // The complete types, and the forward declarations of a `typedef`.
    for ty in [
        "struct {byte b;}",
        "struct packed {byte b;}",
        "struct packed signed {byte b, c; bit d;} [1:0]",
        "union packed {byte b; bit [7:0] c;}",
        "union tagged packed {byte b;}",
        "enum {A}",
        "enum {A, B = 2, C[2]}",
        "enum b_t {A, B}",
        "enum pkg::t {A, B}",
        "enum b_t [1:0] {A, B}",
        "enum logic [1:0] {A, B} [1:0]",
        "type(n)",
    ] {
        ok(&format!(
            "module m; typedef {ty} t; {ty} v; \
             initial for (int i = 0, {ty} k = 2; i < 2; i++) ; endmodule"
        ));
    }
    for keyword in ["struct", "union", "enum"] {
        let parsed = ok(&format!(
            "module m; typedef {keyword} t; initial begin typedef {keyword} \\u ; end endmodule"
        ));
        let forward: Vec<_> = parsed
            .syntax()
            .descendants()
            .filter_map(iapyx_syntax::ast::TypedefDecl::cast)
            .map(|decl| (decl.is_forward(), decl.basic_data_type()))
            .collect();
        assert_eq!(forward, [(true, Some(keyword)); 2]);
    }
}

/// Telling a declaration from an assignment after a comma of a `for` header
/// looks past the brackets of a select or of a dimension. Where nothing
/// closes them, that costs no walk over the rest of the file for each token
/// of it, nor one for each target, also where the brackets that close them
/// all stand after the header: a header with open brackets takes about as
/// long as one that closes them. With such walks the open ones took over a
/// hundred times as long. Nor does looking past a scoped name start over at
/// each of its parts.
#[test]
fn the_lookahead_in_a_for_header_takes_linear_time() {
    let fastest = |source: &str| {
        (0..3)
            .map(|_| {
                let start = Instant::now();
                let parsed = parse_systemverilog(source);
                let took = start.elapsed();
                assert_eq!(parsed.syntax().text(), source);
                took
            })
            .min()
            .unwrap()
    };
    let wires: String = (0..8_000).map(|n| format!("wire w{n};\n")).collect();
    let header = |init: &str, rest: &str| {
        format!("module m; initial for ({init}; i < 2; i++) ;\n{rest}endmodule\n")
    };
    for (open, closed) in [
        // One open bracket before a long file.
        (
            header("i = 0, a[0 = 1", &wires),
            header("i = 0, a[0] = 1", &wires),
        ),
        (
            header("int i = 0, b_t k[0 = 1", &wires),
            header("int i = 0, b_t k[0] = 1", &wires),
        ),
        // Many of them in one list.
        (
            header(&format!("i = 0{}", ", a[0 = 1".repeat(8_000)), ""),
            header(&format!("i = 0{}", ", a[0] = 1".repeat(8_000)), ""),
        ),
        // The same, each closed by a bracket at the end of the file.
        (
            header(
                &format!("i = 0{}", ", a[0 = 1".repeat(8_000)),
                &"]".repeat(8_000),
            ),
            header(
                &format!("i = 0{}", ", a[0] = 1".repeat(8_000)),
                &"]".repeat(8_000),
            ),
        ),
        // A long scoped name, against as many names in a list.
        (
            header(&format!("i = 0, {}j = 1", "p::".repeat(8_000)), ""),
            header(&format!("i = 0{}", ", j = 1".repeat(8_000)), ""),
        ),
    ] {
        let (open_took, closed_took) = (fastest(&open), fastest(&closed));
        assert!(
            open_took < closed_took * 10,
            "{}...: {open_took:?}, and {closed_took:?} for its control",
            &open[..50]
        );
    }
}

/// What the header of a `for` read before a type of its own after a comma
/// is as it was: an ordinary declaration takes one type, so a second type
/// in its list is the error it was, where it was; and a header read as
/// Verilog-2005 declares nothing (IEEE 1364-2005 Annex A.6.8).
#[test]
fn a_type_after_a_comma_starts_a_declaration_in_a_for_header_only() {
    for (declaration, at, message) in [
        ("int a, b_t k;", "k;", "expected `;`, found `k`"),
        ("int a = 0, b_t k = 2;", "k =", "expected `;`, found `k`"),
        ("int a, pkg::t k;", "::", "expected `;`, found `::`"),
        ("int a, bit c;", ", bit", "expected `;`, found `,`"),
        ("int a, var b_t k;", ", var", "expected `;`, found `,`"),
    ] {
        for source in [
            format!("module m; {declaration} endmodule"),
            format!("module m; initial begin {declaration} end endmodule"),
        ] {
            let parsed = round_trip(&source);
            assert!(
                parsed.render("test.sv").starts_with(&format!(
                    "test.sv:1:{}: error: {message}\n",
                    position(&source, at).1
                )),
                "{source}\n{}",
                parsed.render("test.sv")
            );
        }
    }
    ok("module m; int a, b = 2, c [2]; initial begin int d = 0, e; end endmodule");

    for header in [
        "integer i = 0",
        "integer i = 0, reg c = 1",
        "i = 0, integer k = 2",
        "reg [3:0] k = 0",
        // `int` and `b_t` are names there, and no name follows a name.
        "int i = 0, b_t k = 2",
        "b_t k = 2",
    ] {
        let source =
            format!("module m; integer i; initial for ({header}; i < 2; i = i + 1) ; endmodule");
        let parsed = Language::Verilog2005.parse(&source);
        assert!(!parsed.is_ok(), "{source}");
        assert_eq!(parsed.syntax().text(), source.as_str());
        assert!(
            node(&parsed, FOR_SPEC).child_node(VAR_DECL).is_none(),
            "{source}"
        );
    }
}

#[test]
fn a_concatenation_can_be_an_assignment_target_but_cannot_stand_alone() {
    use Language::{SystemVerilog, Verilog2005};

    for (language, target, kind) in [
        (Verilog2005, "{a, b}", CONCAT),
        (SystemVerilog, "{a, b}", CONCAT),
        (SystemVerilog, "{<<{a, b}}", STREAM_CONCAT),
        (SystemVerilog, "{>>{a, b}}", STREAM_CONCAT),
    ] {
        let source = format!("module m; reg a, b; initial begin {target}; a = b; end endmodule");
        let parsed = language.parse(&source);
        assert_eq!(parsed.syntax().text(), source);
        assert_eq!(
            parsed.render("test.v"),
            format!(
                "test.v:1:{}: error: a concatenation cannot be a statement\n",
                position(&source, "; a = b").1
            ),
            "{language:?} {source}"
        );
        assert!(parsed.syntax().descendant(TASK_ENABLE).is_none());
        let statements: Vec<_> = node(&parsed, SEQ_BLOCK).child_nodes(STMT).collect();
        assert_eq!(statements.len(), 2);
        let error = statements[0].child_node(ERROR).unwrap();
        assert_eq!(error.text(), format!("{target};"));
        assert_eq!(error.child_node(kind).unwrap().text(), target);
        assert_eq!(
            statements[1].child_node(BLOCKING_ASSIGN).unwrap().text(),
            "a = b;"
        );

        let source = format!(
            "module m; reg a, b; reg [1:0] c; initial begin \
             {target} = c; {target} <= c; ping; end endmodule"
        );
        let parsed = language.parse(&source);
        assert!(
            parsed.is_ok(),
            "{language:?} {source}\n{}",
            parsed.render("test.v")
        );
        for (operator, assignment) in [("=", BLOCKING_ASSIGN), ("<=", NONBLOCKING_ASSIGN)] {
            let statement = node(&parsed, assignment);
            assert_eq!(statement.text(), format!("{target} {operator} c;"));
            let lvalue = statement.child_node(LVALUE).unwrap();
            assert_eq!(lvalue.child_node(kind).unwrap().text(), target);
        }
        assert_eq!(node(&parsed, TASK_ENABLE).text(), "ping;");
    }
}

#[test]
fn a_call_result_select_can_be_a_value_or_receiver_but_cannot_stand_alone() {
    for value in [
        "f()[0]",
        "c.m().args[0]",
        "(c).m()[0]",
        "(c).m()[3:0]",
        "(c).x[0]",
    ] {
        let source = format!("module m; initial begin {value}; c.m().t(); end endmodule");
        let parsed = round_trip(&source);
        assert_eq!(
            parsed.render("test.sv"),
            format!(
                "test.sv:1:{}: error: a select of a call result cannot be a statement\n",
                position(&source, "; c.m()").1
            )
        );
        assert_eq!(
            node(&parsed, ERROR).child_node(SELECT_EXPR).unwrap().text(),
            value
        );
        assert_eq!(node(&parsed, TASK_ENABLE).text(), "c.m().t();");
    }
    ok("module m; initial begin out = f()[0]; c.m().args[0].t(); end endmodule");
    let parsed = ok("module m; initial (b).xs[0].m(); endmodule");
    let call = node(&parsed, TASK_ENABLE).child_node(MEMBER_EXPR).unwrap();
    assert_eq!(call.child_node(SELECT_EXPR).unwrap().text(), "(b).xs[0]");
}

#[test]
fn a_write_through_a_call_requires_a_member_that_can_name_a_variable() {
    for (target, write) in [
        ("f()[0]", "= 1"),
        ("f()[0]", "+= 1"),
        ("f()[0]", "<= 1"),
        ("f()[0]", "++"),
        ("make().g()", "= 1"),
        ("make().g()[0][1]", "--"),
        ("bag().unique", "= 1"),
        ("bag().sum with (item)", "+= 1"),
        ("{a, f()[0]}", "= 1"),
        ("{>>{a, make().g()}}", "= 1"),
    ] {
        let source =
            format!("module m; initial begin {target} {write}; next_stmt(); end endmodule");
        let parsed = round_trip(&source);
        assert_eq!(
            parsed.render("test.sv"),
            format!(
                "test.sv:1:{}: error: a call result is not a variable\n",
                position(&source, write).1
            ),
            "{target} {write}"
        );
        assert_eq!(node(&parsed, TASK_ENABLE).text(), "next_stmt();");
        // The tree answers as the parser did.
        assert!(
            ast::Lvalue::from_syntax(node(&parsed, LVALUE)).writes_call_result(),
            "{target} {write}"
        );
    }
    for target in [
        "make().x[0]",
        "make().g()[0].x[f()]",
        "{a[f()], make().x}",
        "a[f()[0]]",
        "{>>{a, make().x}}",
    ] {
        let parsed = ok(&format!("module m; initial {target} = 1; endmodule"));
        assert!(
            !ast::Lvalue::from_syntax(node(&parsed, LVALUE)).writes_call_result(),
            "{target}"
        );
    }
    for body in [
        "initial ++f()[0];",
        "initial out = f()[0]++;",
        "initial out = --make().g();",
        "initial out = (f()[0] = 0);",
        "sequence s; (a, make().g() += 1); endsequence",
    ] {
        let parsed = round_trip(&format!("module m; {body} endmodule"));
        assert!(
            parsed
                .render("test.sv")
                .contains("a call result is not a variable"),
            "{body}"
        );
    }
    ok(concat!(
        "module m; initial begin out = f()[0]; make().x[0] = 1; ",
        "make().g()[0].x[f()]++; out = f()[0] <= 1; ",
        "{a[f()], make().x} = 0; end endmodule",
    ));
}

/// A call is no target in IEEE 1364-2005 §A.8.5 either. One in an index of
/// the target is read.
#[test]
fn a_write_to_a_call_is_an_error_in_both_languages() {
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        for (item, writes) in [
            ("initial f(1) = 1;", true),
            ("initial f(1) <= 1;", true),
            ("initial {a, {f(1), b}} = 1;", true),
            ("initial for (f(1) = 0; a; a = 0) ;", true),
            ("initial force f(1) = 1;", true),
            ("initial release f(1);", true),
            ("assign f(1) = 1;", true),
            ("initial v[f(1)] = 1;", false),
            ("initial {a, v[f(1)]} <= 1;", false),
            ("assign v[f(1)] = 1;", false),
        ] {
            let parsed = language.parse(&format!("module m; {item} endmodule"));
            let errors: Vec<_> = parsed
                .diagnostics()
                .iter()
                .map(|error| error.message.as_str())
                .collect();
            let expected: &[&str] = if writes {
                &["a call result is not a variable"]
            } else {
                &[]
            };
            assert_eq!(errors, expected, "{language:?} {item}");
            assert_eq!(
                ast::Lvalue::from_syntax(node(&parsed, LVALUE)).writes_call_result(),
                writes,
                "{language:?} {item}"
            );
        }
    }
}

#[test]
fn only_builtin_method_keywords_can_name_a_member_after_a_call() {
    for receiver in ["make()", "obj", "$root.top", "$root.top.make()"] {
        for member in ["endmodule", "if()", "this", "super", "new()"] {
            let source = format!("module m; initial out = {receiver}.{member}; endmodule");
            let parsed = round_trip(&source);
            let column = position(&source, &format!(".{member}")).1 + 1;
            assert!(
                parsed
                    .render("test.sv")
                    .starts_with(&format!("test.sv:1:{column}: error: expected a name")),
                "{source}\n{}",
                parsed.render("test.sv")
            );
        }
        for method in ["unique", "and", "or", "xor", "sum", r"\if "] {
            ok(&format!(
                "module m; initial out = {receiver}.{method}(); endmodule"
            ));
        }
    }
    let parsed = ok(concat!(
        r"class C; function int \if (); return 1; endfunction endclass ",
        r"module m; function C make(); make = new; endfunction int out; initial out = make().\if (); endmodule"
    ));
    let member = ast::MemberExpr::cast(node(&parsed, MEMBER_EXPR)).unwrap();
    assert_eq!(member.name(), Some(r"\if"));
    assert!(member.args().is_some());
    ok(concat!(
        "class A; endclass class B extends A; function new(); super.new(); endfunction endclass ",
        "module m; B b; initial b = B::new(); endmodule"
    ));
}

/// After a parenthesized expression IEEE 1800 reads a member of its value,
/// `(v).a`, and a method called on it, `(c).m()`, and after a cast
/// `s_t'(y).a` a member of a value of the type the cast names (Annex A.8.1;
/// §6.24): the parentheses are the expression they enclose, and the cast
/// has the type written before its apostrophe. Each is the node a suffix
/// after a call is, a `MEMBER_EXPR` whose first child is the expression it
/// applies to, so a chain nests to the left. A member is read after the `)`
/// and after the cast alone: a select of a parenthesized expression,
/// `(v)[3:0]`, is not read, nor is a member after a sequence in
/// parentheses, `(a ##1 b).matched`. IEEE 1364-2005 has none of the
/// readings: read as Verilog-2005, the `.` and the `'` are errors where they
/// stand. The references part on the forms: Verilator 5.054 lints the
/// parenthesized ones without an error and reads a cast as having the type
/// it names, and Icarus Verilog 13.0 reports a syntax error at each.
#[test]
fn a_member_or_a_method_call_after_a_parenthesized_expression_or_a_cast() {
    let parsed = ok(concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "class D; int x; int z[3]; endclass\n",
        "class C; D d; function D f(input int a); f = new; endfunction endclass\n",
        "function C make(); make = new; endfunction\n",
        "module top;\n",
        "  s_t v;\n",
        "  int y;\n",
        "  s_t arr[4];\n",
        "  C a, b, c;\n",
        "  int out;\n",
        "  wire [31:0] w = (v).b;\n",
        "  wire [31:0] z = s_t'(y).b;\n",
        "  initial begin\n",
        "    out = (v).a;\n",
        "    out = ((v)).b;\n",
        "    out = (arr[0]).a;\n",
        "    out = (c).f(1).x;\n",
        "    out = (a:b:c).f(1).x;\n",
        "    out = (make()).x;\n",
        "    out = s_t'(y).a;\n",
        "    out = (s_t'(y)).a;\n",
        "    out = ((make()).d).x;\n",
        "    if ((v).a) out = (c).f(1).z[1];\n",
        "  end\n",
        "endmodule\n",
    ));
    // The first node of a kind under `parsed` whose text is `text`.
    fn found(parsed: &iapyx_syntax::Parse, text: &str, kind: SyntaxKind) -> SyntaxNode {
        parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == kind && node.text() == text)
            .unwrap_or_else(|| panic!("no {kind:?} with the text {text:?}"))
    }
    let member = |text: &str| ast::MemberExpr::cast(found(&parsed, text, MEMBER_EXPR)).unwrap();

    // A member of the value a parenthesized expression has: the
    // parentheses are the receiver, and the member has no argument list.
    for (text, name, receiver) in [
        ("(v).a", "a", "(v)"),
        ("((v)).b", "b", "((v))"),
        ("(arr[0]).a", "a", "(arr[0])"),
        ("(make()).x", "x", "(make())"),
    ] {
        let member = member(text);
        let value = member.receiver().unwrap();
        assert_eq!(value.text(), receiver, "{text}");
        assert!(matches!(value, Expr::Node(ExprKind::Paren(_))), "{text}");
        assert_eq!(member.name(), Some(name), "{text}");
        assert!(member.args().is_none(), "{text}");
    }
    // The parentheses hold the expression itself: a name with its select,
    // or the call whose result has the member.
    let inside = |text: &str, kind: SyntaxKind| {
        let paren = ast::ParenExpr::cast(found(&parsed, text, PAREN_EXPR)).unwrap();
        assert!(matches!(paren.inner().unwrap().kind(), EXPR), "{text}");
        found(&parsed, text, PAREN_EXPR)
            .descendants()
            .find(|node| node.kind() == kind)
            .unwrap_or_else(|| panic!("no {kind:?} in {text:?}"))
    };
    assert_eq!(
        inside("(arr[0])", SELECT).text(),
        "[0]",
        "the index belongs to the name in parentheses"
    );
    let call = ast::Call::cast(inside("(make())", CALL)).unwrap();
    assert_eq!(call.callee().unwrap().name(), Some("make"));
    assert_eq!(call.syntax().text(), "make()");

    // The result of `(c).f(1)` is the receiver of `x`, and the parentheses
    // hold the handle the method is called on.
    let chain = member("(c).f(1).x");
    assert_eq!(chain.name(), Some("x"));
    assert_eq!(chain.receiver().unwrap().text(), "(c).f(1)");
    let method = member("(c).f(1)");
    assert_eq!(method.name(), Some("f"));
    assert_eq!(method.args().unwrap().exprs().count(), 1);
    assert_eq!(method.receiver().unwrap().text(), "(c)");
    let method = member("(a:b:c).f(1)");
    let receiver = method.receiver().unwrap();
    assert_eq!(receiver.text(), "(a:b:c)");
    assert_eq!(
        receiver
            .node()
            .unwrap()
            .child_node(MIN_TYP_MAX)
            .unwrap()
            .text(),
        "a:b:c"
    );

    // A cast is the receiver of a member of a value of the type it names,
    // written before its apostrophe; the parentheses of its operand are its
    // own.
    let cast = member("s_t'(y).a");
    assert_eq!(cast.name(), Some("a"));
    assert!(cast.args().is_none());
    let value = cast.receiver().unwrap();
    assert_eq!(value.text(), "s_t'(y)");
    let Expr::Node(ExprKind::Cast(ty)) = value else {
        panic!("the receiver of a member after a cast is the cast");
    };
    assert_eq!(ty.type_text(), Some("s_t"));
    assert_eq!(ty.expression().unwrap().text(), "(y)");

    // Parentheses around a cast or around a member keep the outer
    // parentheses as the receiver.
    for (text, kind) in [("(s_t'(y)).a", CAST_EXPR), ("((make()).d).x", MEMBER_EXPR)] {
        let member = member(text);
        let value = member.receiver().unwrap();
        let receiver = &text[..text.rfind(").").unwrap() + 1];
        assert_eq!(value.text(), receiver, "{text}");
        assert!(matches!(value, Expr::Node(ExprKind::Paren(_))), "{text}");
        let paren = ast::ParenExpr::cast(value.node().unwrap().clone()).unwrap();
        assert_eq!(
            paren.inner().unwrap().children().next().unwrap().kind(),
            kind,
            "{text}"
        );
    }

    // A member after a select of a member, as the condition of an `if`: the
    // select is the receiver of the member.
    let select = ast::SelectExpr::cast(found(&parsed, "(c).f(1).z[1]", SELECT_EXPR)).unwrap();
    assert_eq!(select.receiver().unwrap().text(), "(c).f(1).z");
    assert_eq!(select.select().unwrap().text(), "[1]");

    // In the initializer of a net too, and the tree round-trips with
    // comments and white space in the chain.
    assert_eq!(member("(v).b").receiver().unwrap().text(), "(v)");
    assert_eq!(member("s_t'(y).b").receiver().unwrap().text(), "s_t'(y)");
    let source = concat!(
        "module top; s_t v; int out;\n",
        "  initial out = ( /* the value */ v )\n",
        "    .a;\n",
        "endmodule\n",
    );
    let spaced = ok(source);
    let spaced =
        ast::MemberExpr::cast(found(&spaced, "( /* the value */ v )\n    .a", MEMBER_EXPR))
            .unwrap();
    assert_eq!(spaced.name(), Some("a"));
    assert_eq!(spaced.receiver().unwrap().text(), "( /* the value */ v )");

    // A member named by a keyword, a `with` clause after a method called
    // through parentheses, an attribute instance before its argument list,
    // and a select after a member of a cast.
    let parsed = ok(concat!(
        "module top;\n",
        "  typedef struct packed {int a; int b;} s_t;\n",
        "  typedef int q_t[$];\n",
        "  function q_t bag(); bag = {1, 2}; endfunction\n",
        "  class C; int x; function int g(); return x; endfunction endclass\n",
        "  C c;\n",
        "  int y;\n",
        "  int out;\n",
        "  initial begin\n",
        "    out = (bag()).unique;\n",
        "    out = (bag()).sum() with (item > 0);\n",
        "    out = (c).g (* keep *) ();\n",
        "    out = s_t'(y).a[3:0];\n",
        "    out = (c).x;\n",
        "  end\n",
        "endmodule\n",
    ));
    let member = |text: &str| ast::MemberExpr::cast(found(&parsed, text, MEMBER_EXPR)).unwrap();
    let keyword = member("(bag()).unique");
    assert_eq!(keyword.name(), Some("unique"));
    assert_eq!(
        keyword
            .syntax()
            .child_node(PATH_NAME)
            .unwrap()
            .first_token()
            .unwrap()
            .kind(),
        KW_unique
    );
    let with = member("(bag()).sum() with (item > 0)");
    assert_eq!(with.name(), Some("sum"));
    assert!(with.args().is_some());
    assert!(with.syntax().child_node(WITH_CLAUSE).is_some());
    let attributed = member("(c).g (* keep *) ()");
    assert_eq!(attributed.name(), Some("g"));
    assert_eq!(attributed.args().unwrap().exprs().count(), 0);
    assert_eq!(
        attributed.syntax().child_node(ATTRIBUTE).unwrap().text(),
        "(* keep *)"
    );
    let select = ast::SelectExpr::cast(found(&parsed, "s_t'(y).a[3:0]", SELECT_EXPR)).unwrap();
    assert_eq!(select.receiver().unwrap().text(), "s_t'(y).a");
    assert_eq!(select.select().unwrap().text(), "[3:0]");

    // In a sequence, a method called through parentheses is a match item,
    // and in a property a member of a name in parentheses is an operand; a
    // member is not read after a sequence in parentheses.
    let parsed = ok(concat!(
        "module m(input clk, a, b);\n",
        "  class C; function void t(int x); endfunction endclass\n",
        "  C h;\n",
        "  int s;\n",
        "  sequence s_q; first_match(a, (h).t(2)); endsequence\n",
        "  assert property (@(posedge clk) (s).a |-> b);\n",
        "endmodule\n",
    ));
    let sequence = ast::SequenceDecl::cast(node(&parsed, SEQUENCE_DECL)).unwrap();
    let expression = sequence.spec().unwrap().expression().unwrap();
    let Expr::Node(ExprKind::FirstMatch(first)) = expression else {
        panic!("expected a first_match in {}", expression.text());
    };
    let items = first.sequence_match_items().collect::<Vec<_>>();
    let [ast::SequenceMatchItem::Member(item)] = items.as_slice() else {
        panic!("expected one member call among the match items");
    };
    assert_eq!(item.receiver().unwrap().text(), "(h)");
    assert_eq!(item.name(), Some("t"));
    assert_eq!(found(&parsed, "(s).a", MEMBER_EXPR).text(), "(s).a");
    for sequence in [
        "a ##1 b",
        "a ? b : a, f()",
        "a ##1 b : a : b",
        "a : a ##1 b : b",
        "a : b : a ##1 b",
    ] {
        let source = format!(
            "module m(input clk, a, b);\n  assert property (@(posedge clk) ({sequence}).matched |-> b);\nendmodule\n"
        );
        let parsed = round_trip(&source);
        assert!(
            parsed.render("test.sv").starts_with(&format!(
                "test.sv:2:{}: error:",
                position(&source, ".matched").1
            )),
            "{}",
            parsed.render("test.sv")
        );
        assert!(parsed
            .syntax()
            .descendants()
            .all(|node| node.kind() != MEMBER_EXPR));
    }

    // A `.` with no name after it is reported at what stands there.
    let source = "module top; int v; initial $display((v).); endmodule\n";
    let parsed = round_trip(source);
    assert_eq!(
        parsed.render("test.sv"),
        format!(
            "test.sv:1:{}: error: expected a name\n",
            position(source, ".)").1 + 1
        )
    );

    // A select is not read after a parenthesized expression or after a
    // cast: the bracket is reported there and is no select of the value.
    for expression in ["(v)[3:0]", "s_t'(y)[3:0]"] {
        let source = format!("module top; initial $display({expression}); endmodule\n");
        let parsed = round_trip(&source);
        assert!(
            parsed.render("test.sv").starts_with(&format!(
                "test.sv:1:{}: error: expected `)`, found `[`\n",
                position(&source, "[3:0]").1
            )),
            "{source}\n{}",
            parsed.render("test.sv")
        );
        assert!(parsed
            .syntax()
            .descendants()
            .all(|node| node.kind() != SELECT_EXPR));
    }

    // IEEE 1364-2005 has none of the readings: the `.` after a
    // parenthesized expression and the `'` of a cast are errors where they
    // stand, and the tree holds no node of the chain.
    for (source, at, message) in [
        (
            "module top; reg [31:0] v; initial $display((v).a); endmodule",
            ".a",
            "expected `)`, found `.`",
        ),
        (
            "module top; reg [31:0] v; initial $display(((v)).b); endmodule",
            ".b",
            "expected `)`, found `.`",
        ),
        (
            "module top; reg [31:0] arr[4]; initial $display((arr[0]).a); endmodule",
            ".a",
            "expected `)`, found `.`",
        ),
        (
            "module top; reg c; initial $display((c).m()); endmodule",
            ".m",
            "expected `)`, found `.`",
        ),
        (
            "module top; reg c; initial $display((make()).x); endmodule",
            ".x",
            "expected `)`, found `.`",
        ),
        (
            "module top; int y; initial $display(s_t'(y).a); endmodule",
            "'(y)",
            "expected a number base after `'`",
        ),
    ] {
        let verilog = parse(source);
        let rendered = verilog.render("test.sv");
        let column = position(source, at).1;
        assert!(
            rendered.starts_with(&format!("test.sv:1:{column}: error: {message}")),
            "{source}\n{rendered}"
        );
        assert!(verilog
            .syntax()
            .descendants()
            .all(|node| node.kind() != MEMBER_EXPR));
        ok(source);
    }
}

#[test]
fn a_case_generate_construct_takes_case_not_casez_or_casex() {
    for (source, keyword, arms) in [
        (
            concat!(
                "module m;\n",
                "  casez (1) 1: wire w; default: wire v;\n",
                "  endcase\n",
                "  wire x;\n",
                "endmodule\n"
            ),
            "casez",
            2,
        ),
        (
            concat!(
                "module m;\n",
                "  casex (1) 1: wire w; endcase\n",
                "  wire x;\n",
                "endmodule\n"
            ),
            "casex",
            1,
        ),
        (
            concat!(
                "module m;\n",
                "  generate\n",
                "    casez (1) 1: wire w; endcase\n",
                "  endgenerate\n",
                "  wire x;\n",
                "endmodule\n"
            ),
            "casez",
            1,
        ),
    ] {
        let language = if source.contains("generate") {
            Language::Verilog2005
        } else {
            Language::SystemVerilog
        };
        let (line, column) = position(source, keyword);
        let parsed = language.parse(source);
        assert_eq!(
            parsed.render("test.sv"),
            format!("test.sv:{line}:{column}: error: expected `case`, found `{keyword}`\n"),
            "{source}"
        );
        assert_eq!(
            parsed.syntax().text(),
            source,
            "the tree does not round-trip"
        );
        let case = ast::GenerateCase::cast(node(&parsed, GENERATE_CASE)).unwrap();
        assert_eq!(case.arms().count(), arms, "{source}");
        assert_eq!(case.selector().unwrap().text(), "1", "{source}");
        assert_eq!(items(&parsed).last().unwrap().kind(), NET_DECL, "{source}");
    }
    for source in [
        "module m;\n  case (1) 1: wire w; default: wire v; endcase\nendmodule\n",
        "module m;\n  initial casez (1) 1: ; default: ; endcase\nendmodule\n",
        "module m;\n  initial casex (1) 1: ; endcase\nendmodule\n",
    ] {
        ok(source);
    }
}

#[test]
fn ref_ports_can_follow_local_declarations() {
    let parsed = ok(
        "module m; task automatic t; const int N=4; (* keep *) const ref logic [N-1:0] a;
        int x; ref int b; b = a; endtask endmodule",
    );
    let ports: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter_map(ast::TfPort::cast)
        .collect();
    assert_eq!(ports.len(), 2);
    assert!(ports[0].is_const());
    assert_eq!(ports[1].direction(), Some("ref"));
}

/// A `const ref` port declared in the body of a task or a function (IEEE
/// 1800-2017 A.2.7: `tf_port_direction ::= port_direction | const ref`) is a
/// `TF_PORT` that is `const` and whose direction is `ref`, with and without
/// an attribute instance before it, and the declarations after it are read
/// with it. Read as a variable declaration instead, `ref` was reported in
/// place of a data type and the declarations after it were lost. Icarus
/// Verilog 13.0 (`-g2012`) reports a syntax error at each form below and
/// Verilator 5.054 reads each, so the grammar decides.
#[test]
fn a_const_ref_port_in_the_body_of_a_task_or_a_function_is_read_with_what_follows_it() {
    // Each program, the declarations of the body as they are read, and the
    // statements after them.
    let programs: [(&str, &[&str], &[&str]); 4] = [
        (
            concat!(
                "module m;\n",
                "  task automatic t;\n",
                "    const ref int r;\n",
                "    int x;\n",
                "    output int y;\n",
                "    begin x = r; y = x; end\n",
                "  endtask\n",
                "endmodule\n",
            ),
            &["const ref int r;", "int x;", "output int y;"],
            &["x = r;", "y = x;"],
        ),
        (
            concat!(
                "module m;\n",
                "  task automatic t;\n",
                "    (* keep *) const ref int r;\n",
                "    int x;\n",
                "    output int y;\n",
                "    begin x = r; y = x; end\n",
                "  endtask\n",
                "endmodule\n",
            ),
            &["(* keep *) const ref int r;", "int x;", "output int y;"],
            &["x = r;", "y = x;"],
        ),
        (
            concat!(
                "module m;\n",
                "  function automatic int f;\n",
                "    const ref int r;\n",
                "    int x;\n",
                "    input int a;\n",
                "    begin x = r + a; f = x; end\n",
                "  endfunction\n",
                "endmodule\n",
            ),
            &["const ref int r;", "int x;", "input int a;"],
            &["x = r + a;", "f = x;"],
        ),
        (
            concat!(
                "module m;\n",
                "  function automatic int f;\n",
                "    (* keep *) const ref int r;\n",
                "    int x;\n",
                "    input int a;\n",
                "    begin x = r + a; f = x; end\n",
                "  endfunction\n",
                "endmodule\n",
            ),
            &["(* keep *) const ref int r;", "int x;", "input int a;"],
            &["x = r + a;", "f = x;"],
        ),
    ];
    for (source, declarations, statements) in programs {
        let parsed = ok(source);
        let ports: Vec<_> = parsed
            .syntax()
            .descendants()
            .filter_map(ast::TfPort::cast)
            .collect();
        assert_eq!(ports.len(), 2, "{source}");
        assert!(ports[0].is_const(), "{source}");
        assert_eq!(ports[0].direction(), Some("ref"), "{source}");
        assert_eq!(ports[0].name(), Some("r"), "{source}");
        assert!(!ports[1].is_const(), "{source}");
        let read: Vec<String> = parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == BLOCK_ITEM)
            .map(|node| node.text().to_owned())
            .collect();
        assert_eq!(read, declarations, "{source}");
        let block = ast::SeqBlock::cast(node(&parsed, SEQ_BLOCK)).unwrap();
        let read: Vec<String> = block
            .statements()
            .map(|stmt| stmt.text().to_owned())
            .collect();
        assert_eq!(read, statements, "{source}");
    }
}

/// A `begin`/`end` block declares no port: its declarations are the
/// `block_item_declaration`s (IEEE 1800-2017 A.2.8), and a
/// `tf_port_declaration` stands in the body of a task or a function alone
/// (A.2.7). So `const ref int r;` is still an error there, `expected a data
/// type` at the `ref`, and no `TF_PORT` is read. Both references refuse each
/// form below with a syntax error.
#[test]
fn a_const_ref_port_in_a_begin_and_end_block_is_still_an_error() {
    for source in [
        concat!(
            "module m;\n",
            "  initial begin\n",
            "    const ref int r;\n",
            "    int x;\n",
            "    x = r;\n",
            "  end\n",
            "endmodule\n",
        ),
        concat!(
            "module m;\n",
            "  initial begin : b\n",
            "    const ref int r;\n",
            "    int x;\n",
            "    x = r;\n",
            "  end\n",
            "endmodule\n",
        ),
        concat!(
            "module m;\n",
            "  initial begin : b\n",
            "    (* keep *) const ref int r;\n",
            "    int x;\n",
            "    x = r;\n",
            "  end\n",
            "endmodule\n",
        ),
    ] {
        let parsed = round_trip(source);
        let (line, column) = position(source, "ref int r;");
        let (next_line, next_column) = position(source, "int x;");
        assert_eq!(
            parsed.render("test.sv"),
            format!(
                "test.sv:{line}:{column}: error: expected a data type\n\
                 test.sv:{next_line}:{next_column}: error: expected a statement, found `int`\n"
            ),
            "{source}"
        );
        assert!(
            parsed
                .syntax()
                .descendants()
                .all(|node| node.kind() != TF_PORT),
            "{source}"
        );
    }
}

/// IEEE 1800-2017 A.2.2.3 adds the time literal and the package scope to
/// `delay_value`. The operand after it is the value, the terminals of the
/// gate or the statement, as in Verilog-2005.
#[test]
fn a_bare_delay_of_ieee_1800_ends_before_the_operand_that_follows_it() {
    for (delay, value) in [
        ("#1ns", "-x"),
        ("#1.5ns", "&x"),
        ("#1", "'b0"),
        ("#D", "'1"),
        ("#D", "'{1, 2}"),
        ("#D", "(x & y)"),
        ("#D", "x -> y"),
        ("#pk::P", "(x & y)"),
        ("#pk::P", "-x"),
        ("#$unit::U", "-x"),
        ("#(pk::P)", "-x"),
    ] {
        let source = format!("module m; initial q <= {delay} {value}; endmodule");
        let parsed = ok(&source);
        assert_eq!(delays(&parsed), [delay], "{source}");
        let assign = ast::NonblockingAssign::cast(node(&parsed, NONBLOCKING_ASSIGN)).unwrap();
        assert_eq!(assign.value().unwrap().text(), value, "{source}");
    }
    for (item, delay, kind, rest) in [
        ("initial #D ++i;", "#D", INC_DEC_STMT, "++i;"),
        ("initial #1 --i;", "#1", INC_DEC_STMT, "--i;"),
        ("initial #1ns -> e;", "#1ns", EVENT_TRIGGER, "-> e;"),
        ("initial #pk::P q = 1;", "#pk::P", BLOCKING_ASSIGN, "q = 1;"),
        (
            "initial #$unit::U q = 1;",
            "#$unit::U",
            BLOCKING_ASSIGN,
            "q = 1;",
        ),
        ("initial ->> #D e;", "#D", EVENT_TRIGGER, "->> #D e;"),
        ("and #pk::P (o, x, y);", "#pk::P", INSTANCE, "(o, x, y)"),
        ("wire #pk::P w = -x;", "#pk::P", DECL_ITEM, "w = -x"),
    ] {
        let source = format!("module m; {item} endmodule");
        let parsed = ok(&source);
        assert_eq!(delays(&parsed), [delay], "{source}");
        assert_eq!(node(&parsed, kind).text(), rest, "{source}");
    }
    let parsed = ok(concat!(
        "module m(input clk);\n",
        "  clocking ck @(posedge clk);\n",
        "    default input #1step output #D;\n",
        "    input posedge #1ns a;\n",
        "    output #pk::P b;\n",
        "    input #(D + 1) c;\n",
        "  endclocking\n",
        "endmodule\n",
    ));
    assert_eq!(delays(&parsed), ["#1", "#D", "#1ns", "#pk::P", "#(D + 1)"]);
    assert_eq!(node(&parsed, CLOCKING_SKEW).text(), "#1step");
}

/// What `delay_value` does not hold needs parentheses in IEEE 1800 too: an
/// unsized number, a hierarchical name, a name in a class of a package. Each
/// is reported once, and what follows is read.
#[test]
fn a_delay_of_ieee_1800_that_is_an_expression_requires_parentheses() {
    // The delay, and where in it the diagnostic stands.
    for (delay, token) in [
        ("#'1", "'1"),
        ("#'d5", "'d"),
        ("#8'd5", "'d"),
        ("#D + 1", "+"),
        ("#1ns + 1", "+"),
        ("#-1", "-"),
        ("#top.t", "."),
        ("#pk::C::Q", "::Q"),
        ("#this.d", "this"),
        ("#1:2:3", ":"),
    ] {
        for (place, closer) in [
            ("initial @ q = 1;", ""),
            ("initial ->> @ e;", ""),
            ("wire @ w;", ""),
            ("assign @ w = x;", ""),
            ("and @ g (o, x, y);", ""),
            ("clocking ck @@(posedge clk); input @ a;", " endclocking"),
            (
                "clocking ck @@(posedge clk); default input posedge @;",
                " output b; endclocking",
            ),
        ] {
            let item = place
                .replace("@@", "\0")
                .replacen('@', delay, 1)
                .replace('\0', "@")
                + closer;
            let source = format!("module m;\n  {item}\n  wire tail;\nendmodule\n");
            let parsed = parse_systemverilog(&source);
            let column =
                3 + item.rfind(delay).unwrap() + 1 + delay[1..].find(token).expect("the token");
            assert_eq!(
                parsed.render("m.sv"),
                format!(
                    "m.sv:2:{column}: error: a delay that is an expression requires parentheses\n"
                ),
                "{item}"
            );
            assert_eq!(parsed.syntax().text(), source);
            let last = items(&parsed).pop();
            assert!(
                matches!(&last, Some(Item::Net(net)) if net.names()[0].name() == Some("tail")),
                "{item}"
            );
        }
    }
    // `#1step` is a clocking skew alone (§14.4).
    let parsed = parse_systemverilog("module m; initial #1step q = 1; endmodule");
    assert!(!parsed.is_ok());
}

#[test]
fn a_closing_label_of_an_unnamed_generate_or_clocking_block_is_reported() {
    // A label repeats the name of the block it closes (A.4.2, A.6.11), and a
    // block written without a name has none to repeat.
    for (item, block) in [
        ("if (1) begin end : other", "generate block"),
        ("if (1) begin : g end else begin end : g", "generate block"),
        (
            "case (1) default: begin end : other endcase",
            "generate block",
        ),
        (
            "for (genvar i = 0; i < 2; i++) begin end : other",
            "generate block",
        ),
        ("generate begin end : other endgenerate", "generate block"),
        (
            "if (1) begin : g if (1) begin end : g end",
            "generate block",
        ),
        ("if (1) begin end : \\other ", "generate block"),
        (
            "default clocking @(posedge c); endclocking : other",
            "clocking block",
        ),
        (
            "global clocking @(posedge c); endclocking : other",
            "clocking block",
        ),
    ] {
        let source = format!("module m;\n{item}\nendmodule\n");
        let column = item.rfind(" : ").unwrap() + 4;
        let parsed = parse_systemverilog(&source);
        assert_eq!(
            parsed.render("m.sv"),
            format!("m.sv:2:{column}: error: a closing label requires a named {block}\n"),
            "{item}"
        );
        assert_eq!(parsed.syntax().text(), source);
    }
    // Either spelling of the opening name names the block.
    ok("module m; if (1) g : begin end : g if (1) begin : h end : h endmodule");
    ok("module m; default clocking cb @(posedge c); endclocking : cb endmodule");
}

#[test]
fn a_nettype_resolution_function_in_a_scope_and_a_delayed_net() {
    ok(concat!(
        "module m;\n",
        "  nettype logic a with p::res;\n",
        "  nettype logic b with p::C::res;\n",
        "  nt #5 c, d = e;\n",
        "  p::nt #D f [2];\n",
        "endmodule\n",
        "p::nt #5 g;\n",
    ));
}

#[test]
fn a_statement_may_instantiate_a_checker_of_the_compilation_unit() {
    let parsed = ok("module m; initial $unit::ck u(); endmodule\n");
    let tree = format!("{:#?}", parsed.syntax());
    assert!(tree.contains("INSTANTIATION"), "{tree}");
    assert!(!tree.contains("TASK_ENABLE"), "{tree}");
}

#[test]
fn a_checker_item_can_name_its_checker_through_the_compilation_unit() {
    ok(concat!(
        "checker ck(event e); endchecker\n",
        "checker outer(event e); $unit::ck nested(e); endchecker\n",
        "module top; logic clk; $unit::ck direct(posedge clk);\n",
        "  if (1) begin : g $unit::ck instance_array[2](negedge clk); end endmodule\n",
    ));
}
