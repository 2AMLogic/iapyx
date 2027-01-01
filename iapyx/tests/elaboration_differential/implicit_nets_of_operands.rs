//! Implicit nets for the operands of a connection and of a concatenation a
//! continuous assignment drives, and for a name a later declaration of an
//! enclosing scope spells (#1458).

use super::*;

use iapyx::design::NetType;

const LANGUAGES: [Language; 2] = [Language::Verilog2005, Language::SystemVerilog];

/// A module `top` around `body`, with one- and two-bit input modules
/// and one- and two-bit output modules, under `directive`.
fn program(directive: &str, body: &str) -> String {
    format!(
        "{directive}module leaf(input wire p); endmodule\n\
         module pair(input wire [1:0] p); endmodule\n\
         module outp(output wire [1:0] p); endmodule\n\
         module outl(output wire p); endmodule\n\
         module top; {body} endmodule\n"
    )
}

/// `source` written under `name` in the scratch directory. The extension is
/// `.v`, which leaves the language to the flags of each reference.
fn written(work: &Scratch, name: &str, source: &str) -> PathBuf {
    let path = work.path().join(format!("{name}.v"));
    fs::write(&path, source).expect("the source");
    path
}

/// What iapyx elaborates `source` to, read as `language`.
fn elaborated(source: &str, language: Language) -> Elaborated {
    elaborate(vec![SourceFile::new("top.v", language.parse(source))], None)
}

/// The object `path` names.
fn object(found: &Elaborated, path: &str) -> ObjectId {
    match found.design.find(path) {
        Some(Found::Object(object)) => object,
        other => panic!("`{path}` is {other:?}, not an object"),
    }
}

/// Whether the object `path` names is an implicit scalar `wire`.
fn is_implicit_wire(found: &Elaborated, path: &str) -> bool {
    let net = found.design.object(object(found, path));
    net.implicit
        && net.kind == ObjKind::Net(NetType::Wire)
        && found.design.r#type(net.ty).width() == Some(1)
}

/// The target of the one continuous assignment of the design.
fn driven(found: &Elaborated) -> ExprKind {
    let mut targets = found
        .design
        .processes()
        .iter()
        .filter_map(|process| match &process.kind {
            ProcessKind::Continuous { assigns, .. } => Some(assigns),
            _ => None,
        })
        .flat_map(|assigns| assigns.iter().map(|assign| assign.lhs));
    let target = targets.next().expect("a continuous assignment");
    assert_eq!(targets.next(), None, "one continuous assignment");
    found.design.expr(target).kind.clone()
}

/// An identifier used in the port connection list of a module instance, in
/// the terminal list of a primitive instance or on the left of a continuous
/// assignment is an implicit scalar net of the default net type when
/// nothing declares it (IEEE 1364-2005 §4.5; IEEE 1800-2017 §6.10), as an
/// operand of an operator or of a concatenation as well as alone. Both
/// references read each program, in either language, and so does
/// elaboration, which declares one net for each name. Under
/// `` `default_nettype none `` (IEEE 1364-2005 §19.2; IEEE 1800-2017 §22.8)
/// both refuse each program at each name, and elaboration reports each name
/// where it is written and declares nothing for it.
#[test]
fn an_operand_of_a_connection_or_of_a_driven_concatenation_is_an_implicit_net_as_the_references_read_it(
) {
    // The body of `top` and the names it leaves undeclared.
    const ROWS: [(&str, &[&str]); 4] = [
        ("leaf u(.p(~x));", &["x"]),
        ("pair u(.p({x, y}));", &["x", "y"]),
        ("wire y; and g(y, ~a, b);", &["a", "b"]),
        ("assign {x, y} = 2;", &["x", "y"]),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "implicit-nets-of-operands");
    let mut failures = Vec::new();
    for (index, (body, undeclared)) in ROWS.into_iter().enumerate() {
        let declared = program("", body);
        let forbidden = program("`default_nettype none\n", body);
        let declared_path = written(&work, &format!("declared{index}"), &declared);
        let forbidden_path = written(&work, &format!("forbidden{index}"), &forbidden);
        for language in LANGUAGES {
            let at = format!("`{body}` read as {language:?}");
            let found = elaborated(&declared, language);
            if !found.diagnostics.is_empty() {
                failures.push(format!("{at}: iapyx reports {}", found.render()));
            } else {
                for name in undeclared {
                    if !is_implicit_wire(&found, &format!("top.{name}")) {
                        failures.push(format!("{at}: `{name}` is no implicit scalar wire"));
                    }
                }
            }
            // One error at each name, in the order they are written, and no
            // object for it.
            let found = elaborated(&forbidden, language);
            let reported: Vec<(usize, String)> = found
                .diagnostics
                .iter()
                .map(|diagnostic| {
                    let loc = diagnostic.loc.expect("a location");
                    (loc.start as usize, diagnostic.message.clone())
                })
                .collect();
            let top = forbidden.find("module top;").expect("the module");
            let mut from = top + forbidden[top..].find(body).expect("the body");
            if let Some(after) = body.find("and g(y,") {
                from += after + "and g(y,".len();
            }
            let wanted: Vec<(usize, String)> = undeclared
                .iter()
                .map(|name| {
                    let start = from + forbidden[from..].find(name).expect("the name");
                    from = start + name.len();
                    (
                        start,
                        format!(
                            "`{name}` is not declared, and `default_nettype none` forbids an \
                             implicit net"
                        ),
                    )
                })
                .collect();
            if reported != wanted {
                failures.push(format!(
                    "{at}, under `default_nettype none`: wanted {wanted:?}, iapyx: {reported:?}"
                ));
            }
            for name in undeclared {
                if found.design.find(&format!("top.{name}")).is_some() {
                    failures.push(format!(
                        "{at}, under `default_nettype none`: `{name}` is declared"
                    ));
                }
            }
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let model = work.path().join("case.vvp");
                let (accepted, printed) =
                    reference_stderr(simulator, &flags, &declared_path, &model);
                if !accepted {
                    failures.push(format!("{at}: {simulator} {version} refused it: {printed}"));
                }
                let (accepted, printed) =
                    reference_stderr(simulator, &flags, &forbidden_path, &model);
                for name in undeclared {
                    // Icarus Verilog names what it cannot bind in a
                    // connection and the net a target lacks; Verilator
                    // names the directive.
                    let named = if *simulator == "iverilog" {
                        printed.contains(&format!("Unable to bind wire/reg/memory `{name}'"))
                            || printed.contains(&format!("Net {name} is not defined"))
                    } else {
                        printed.contains(&format!(
                            "implicit disabled with `default_nettype: '{name}'"
                        ))
                    };
                    if accepted || !named {
                        failures.push(format!(
                            "{at}, under `default_nettype none`: {simulator} {version} accepted \
                             {accepted} and does not refuse `{name}`: {printed}"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An implicit net is assumed for an identifier that "has not been declared
/// previously in the scope" it is used in "or in any scope whose
/// declarations can be directly referenced from" that scope (IEEE 1364-2005
/// §4.5; IEEE 1800-2017 §6.10). A net the module declares after a generate
/// block is therefore not the one the block's assignment drives: the block
/// takes an implicit net of its own, which `g.x` names, and the net of the
/// module stays undriven. Icarus Verilog 13.0 reads it so and prints
/// `g.x=1 top.x=z`; Verilator 5.054 binds the assignment to the later net
/// and refuses `g.x`. Elaboration follows the standard and Icarus Verilog.
/// With the net declared before the block, the three bind the assignment to
/// it.
#[test]
fn a_later_declaration_around_a_generate_block_leaves_its_name_to_an_implicit_net_as_icarus_reads_it(
) {
    const LATER: &str = "module top;\n  if (1) begin : g assign x = 1; end\n  wire x;\n  \
                         initial #1 $display(\"g.x=%b top.x=%b\", g.x, top.x);\nendmodule\n";
    const EARLIER: &str = "module top;\n  wire x;\n  if (1) begin : g assign x = 1; end\n  \
                           initial #1 $display(\"top.x=%b\", top.x);\nendmodule\n";
    const VERILATOR: &str = "Can't find definition of 'x' in dotted variable/method: 'g.x'";
    let references = references();
    let work = Scratch::new("iapyx-elab", "implicit-net-before-a-later-declaration");
    let later = written(&work, "later", LATER);
    let earlier = written(&work, "earlier", EARLIER);
    let mut failures = Vec::new();
    for (index, language) in LANGUAGES.into_iter().enumerate() {
        let generation = match language {
            Language::Verilog2005 => "-g2005",
            Language::SystemVerilog => "-g2012",
        };
        // The block drives a net of its own, which the hierarchical name
        // reads beside the net of the module.
        let found = elaborated(LATER, language);
        assert!(
            found.diagnostics.is_empty(),
            "{language:?}: {}",
            found.render()
        );
        let (local, outer) = (object(&found, "top.g.x"), object(&found, "top.x"));
        assert!(is_implicit_wire(&found, "top.g.x"), "{language:?}");
        assert!(!found.design.object(outer).implicit, "{language:?}");
        assert_eq!(driven(&found), ExprKind::Ref(local), "{language:?}");
        // The assignment and `g.x` name the net of the block, and `top.x`
        // alone the net of the module.
        let named = |object: ObjectId| {
            let design = &found.design;
            let names = |expr: &&iapyx::design::Expr| expr.kind == ExprKind::Ref(object);
            design.exprs().iter().filter(names).count()
        };
        assert_eq!((named(local), named(outer)), (2, 1), "{language:?}");

        // The net declared before the block is the one the block drives.
        let found = elaborated(EARLIER, language);
        assert!(
            found.diagnostics.is_empty(),
            "{language:?}: {}",
            found.render()
        );
        assert_eq!(
            driven(&found),
            ExprKind::Ref(object(&found, "top.x")),
            "{language:?}"
        );
        assert_eq!(found.design.find("top.g.x"), None, "{language:?}");

        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                for (source, printed) in [(&later, "g.x=1 top.x=z\n"), (&earlier, "top.x=1\n")] {
                    match run_iverilog_as(generation, source, work.path(), index) {
                        Ok(output) if output == printed => {}
                        other => failures.push(format!(
                            "{language:?}: {simulator} {version}: wanted {printed:?}, got \
                             {other:?}"
                        )),
                    }
                }
                continue;
            }
            let flags = reference_flags(simulator, language);
            let model = work.path().join("case.vvp");
            let (accepted, printed) = reference_stderr(simulator, &flags, &later, &model);
            if accepted || !printed.contains(VERILATOR) {
                failures.push(format!(
                    "{language:?}: {simulator} {version} accepted {accepted}, printed \
                     {printed:?}, wanted `{VERILATOR}`"
                ));
            }
            let (accepted, printed) = reference_stderr(simulator, &flags, &earlier, &model);
            if !accepted {
                failures.push(format!(
                    "{language:?}: {simulator} {version} refused the net declared first: \
                     {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A name in the index of a select in an input connection is an identifier
/// "used in ... the port connection list" (IEEE 1800-2017 §6.10; IEEE
/// 1364-2005 §4.5), and nothing declaring it, an implicit scalar net is
/// assumed for it. Verilator 5.054 reads it so; Icarus Verilog 13.0
/// declares a net for an operand alone and refuses the index. Elaboration
/// follows the standard and Verilator. A name with a select of its own is
/// refused by the three: the net assumed would be a scalar, which has no
/// bit to select.
#[test]
fn a_name_in_the_index_of_a_select_in_a_connection_is_an_implicit_net_as_verilator_reads_it() {
    const INDEX: &str = "wire [3:0] w; leaf u(.p(w[i]));";
    const BASE: &str = "leaf u(.p(s[0]));";
    let references = references();
    let work = Scratch::new("iapyx-elab", "implicit-net-in-an-index");
    let index = written(&work, "index", &program("", INDEX));
    let base = written(&work, "base", &program("", BASE));
    let mut failures = Vec::new();
    for language in LANGUAGES {
        let found = elaborated(&program("", INDEX), language);
        assert!(
            found.diagnostics.is_empty(),
            "{language:?}: {}",
            found.render()
        );
        assert!(is_implicit_wire(&found, "top.i"), "{language:?}");

        let found = elaborated(&program("", BASE), language);
        let reported: Vec<&str> = found
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(reported, ["nothing declares `s`"], "{language:?}");
        assert_eq!(found.design.find("top.s"), None, "{language:?}");

        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, language);
            let model = work.path().join("case.vvp");
            let (accepted, printed) = reference_stderr(simulator, &flags, &index, &model);
            let icarus = *simulator == "iverilog";
            let refused = printed.contains("Unable to bind wire/reg/memory `i' in `top'");
            if icarus && (accepted || !refused) {
                failures.push(format!(
                    "{language:?}: {simulator} {version} accepted {accepted} the index: \
                     {printed}"
                ));
            } else if !icarus && !accepted {
                failures.push(format!(
                    "{language:?}: {simulator} {version} refused the index: {printed}"
                ));
            }
            let (accepted, printed) = reference_stderr(simulator, &flags, &base, &model);
            if accepted {
                failures.push(format!(
                    "{language:?}: {simulator} {version} accepted the select of `s`: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Cases where iapyx follows Icarus. Pin each reference's verdict
/// and, where relevant, the diagnostic from Verilator.
fn as_icarus(tag: &str, bodies: &[&str], accepts: fn(&str) -> bool, diagnostic: Option<&str>) {
    as_icarus_in(&LANGUAGES, tag, bodies, accepts, diagnostic);
}

/// [`as_icarus`] for bodies that only some of the languages have.
fn as_icarus_in(
    languages: &[Language],
    tag: &str,
    bodies: &[&str],
    accepts: fn(&str) -> bool,
    diagnostic: Option<&str>,
) {
    let references = references();
    let work = Scratch::new("iapyx-elab", tag);
    for (index, body) in bodies.iter().enumerate() {
        let source = program("", body);
        let path = written(&work, &format!("case{index}"), &source);
        for &language in languages {
            let found = elaborated(&source, language);
            assert_eq!(
                !found.has_errors(),
                accepts("iverilog"),
                "{language:?}: {body}: {}",
                found.render()
            );
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let model = work.path().join("case.vvp");
                let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                let expected = accepts(simulator);
                assert!(
                    accepted == expected
                        && (*simulator == "iverilog"
                            || diagnostic.is_none_or(|text| printed.contains(text))),
                    "{language:?}: {body}: {simulator} {version} accepted {accepted}: {printed}"
                );
            }
        }
    }
}

/// The first reference cannot declare a net. Icarus rejects that use
/// before the enclosing declaration and Verilator binds it to that
/// declaration (IEEE 1364-2005 §4.5, IEEE 1800 §6.10).
#[test]
fn a_select_a_constant_or_a_read_cannot_use_a_later_enclosing_declaration() {
    as_icarus(
        "before-enclosing-declaration",
        &[
            "if (1) begin : g leaf u(.p(x[0])); end wire [1:0] x;",
            "if (1) begin : g pair u(.p({x[0], x})); end wire [1:0] x;",
            "if (1) begin : g pair u(.p({x, x[0]})); end wire [1:0] x;",
            "if (1) begin : g leaf v(.p(x[0])); leaf u(.p(x)); end wire [1:0] x;",
            "if (1) begin : g assign {x[0], x} = 1; end wire [1:0] x;",
            "if (1) begin : g pair u(.p({N{N}})); end localparam N = 2;",
            "if (1) begin : g pair u(.p({N, {N{1'b1}}})); end localparam N = 1;",
            "wire [1:0] w; if (1) begin : g pair u(.p({w[N:0], N})); end localparam N = 0;",
            "wire y; if (1) begin : g assign y = x; leaf u(.p(x)); end wire x;",
            "if (1) begin : g initial #1 $display(p); leaf u(.p(p)); end localparam p = 1'b1;",
            "leaf u(.p(p)); wire p;",
            "assign p = 1; wire p;",
            "wire y; if (1) begin : g assign x = 1; assign y = x[1]; end wire [1:0] x;",
            "wire N; if (1) begin : g if (1) begin : h pair u(.p({N{1'b1}})); end localparam N = 2; end",
        ],
        |simulator| simulator == "verilator",
        None,
    );
}

/// A later local declaration can hide an enclosing wire only after
/// that declaration (§23.9). Icarus defers the wildcard connection.
#[test]
fn a_later_local_wire_does_not_hide_a_visible_port_actual() {
    let source = program(
        "",
        r#"wire p = 1'b1;
        if (1) begin : g
            leaf v(.p); leaf u(.p(p)); leaf w(.*);
            wire p = 1'b0;
            initial #1 $display("ports %b %b %b", v.p, u.p, w.p);
        end"#,
    );
    let work = Scratch::new("iapyx-elab", "shadowed-port-actual");
    let path = written(&work, "ports", &source);
    let found = elaborated(&source, Language::SystemVerilog);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let outer = object(&found, "top.p");
    for path in ["top.g.v", "top.g.u", "top.g.w"] {
        let Some(Found::Instance(id)) = found.design.find(path) else {
            panic!("{path}");
        };
        let actual = found.design.instance(id).connections[0].expr.unwrap();
        assert_eq!(
            found.design.expr(actual).kind,
            ExprKind::Ref(outer),
            "{path}"
        );
    }
    for (simulator, _, _) in references() {
        if simulator == "iverilog" {
            assert_eq!(
                lines(&run_iverilog(&path, work.path(), 0).unwrap()),
                ["ports 1 1 0"]
            );
        } else {
            let output = run_verilator_as(Some("1800-2017"), &path, work.path(), 0).unwrap();
            assert_eq!(lines(&output), ["ports 0 0 0"]);
        }
    }
}

#[test]
fn an_implicit_net_is_neither_a_constant_bound_nor_a_vector() {
    as_icarus(
        "implicit-net-selects",
        &[
            "wire [1:0] w; assign {n, w[n:0]} = 2'b10;",
            "wire [1:0] w; assign {n, w[0 +: n]} = 2'b10;",
            "leaf u(.p(~x)); initial $display(x[0]);",
            "leaf u(.p(~x)); initial if (x[0]) $display(1);",
        ],
        |_| false,
        None,
    );
}

/// IEEE 1800 §6.16 allows an integral runtime count for a string.
#[test]
fn a_string_port_accepts_a_runtime_replication_count() {
    let source = r#"module leaf(input var string p);
            initial #1 $display("%s", p);
        endmodule
        module source; int n = 3; string s = "ab"; endmodule
        module top;
            int n = 3;
            string s = "ab";
            source child();
            leaf u(.p({n{s}}));
            leaf v(.p({child.n{child.s}}));
        endmodule"#;
    let work = Scratch::new("iapyx-elab", "runtime-string-count");
    let path = written(&work, "strings", source);
    let found = elaborated(source, Language::SystemVerilog);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (simulator, _, _) in references() {
        if simulator == "iverilog" {
            let error = build_iverilog_as("-g2012", &path, work.path(), 0).unwrap_err();
            assert!(error.contains("type `string` is not supported"), "{error}");
        } else {
            let output = run_verilator_as(Some("1800-2017"), &path, work.path(), 0).unwrap();
            assert_eq!(lines(&output), ["ababab", "ababab"]);
        }
    }
}

#[test]
fn a_later_net_cannot_hide_a_visible_replication_count() {
    as_icarus(
        "visible-replication-count",
        &["localparam N = 2; if (1) begin : g
             if (1) begin : h pair u(.p({N{1'b1}})); end wire N; end"],
        |simulator| simulator == "iverilog",
        Some("Replication value isn't a constant"),
    );
}

/// A wildcard makes an implicit named connection for each remaining
/// port (§23.3.2.4). Icarus defers the wildcard and accepts the later
/// declaration, even though it rejects the equivalent `.p`.
#[test]
fn implicit_port_connections_require_a_previous_declaration() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "implicit-port-order");
    let language = Language::SystemVerilog;
    for shorthand in [".p", ".*"] {
        for (body, prior) in [
            (
                format!("if (1) begin : g leaf v({shorthand}); leaf u(.p(p)); end wire p;"),
                false,
            ),
            (
                format!("if (1) begin : g leaf u(.p(p)); leaf v({shorthand}); end wire p;"),
                true,
            ),
            (format!("leaf v({shorthand}); wire p;"), false),
        ] {
            let source = program("", &body);
            let found = elaborated(&source, language);
            assert_eq!(!found.has_errors(), prior, "{body}: {}", found.render());
            let path = written(&work, "order", &source);
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let (accepted, printed) =
                    reference_stderr(simulator, &flags, &path, &work.path().join("order.vvp"));
                let expected = prior || shorthand == ".*" || *simulator == "verilator";
                assert_eq!(
                    accepted, expected,
                    "{body}: {simulator} {version}: {printed}"
                );
            }
        }
    }
}

/// The references evaluate the function in both constant positions,
/// including the concatenated assignment in its body.
#[test]
fn a_constant_function_can_supply_a_connection_bound_and_count() {
    as_icarus(
        "constant-connection-function",
        &["function integer f(input integer a);
             reg [1:0] r, q;
             begin {r, q} = a; f = q; end
           endfunction
           wire [7:0] w; pair u(.p(w[f(1):0])); pair v(.p({f(2){1'b1}}));"],
        |_| true,
        None,
    );
}

/// A driven net select needs a constant index (IEEE 1364-2005 §6.1,
/// IEEE 1800 A.8.5). Verilator declares a scalar net for the index.
#[test]
fn a_driven_select_cannot_declare_its_index_as_icarus_reports() {
    as_icarus(
        "implicit-net-driven-index",
        &[
            "wire [3:0] w; assign w[i] = 1;",
            "wire [3:0] w; outl u(.p(w[i]));",
            "wire [3:0] w; wire a, b; and g(w[i], a, b);",
        ],
        |simulator| simulator == "verilator",
        Some("creating implicitly: 'i'"),
    );
}

/// A replication or call cannot serve as a net lvalue (IEEE 1800 A.8.5).
#[test]
fn both_references_refuse_a_replication_or_call_as_a_continuous_assignment_target() {
    as_icarus(
        "implicit-net-invalid-target",
        &[
            "assign {2{x}} = 3;",
            "wire x; assign {2{x}} = 3;",
            "function f(input i); f = i; endfunction assign f(x) = 1;",
            "wire x; function f(input i); f = i; endfunction assign f(x) = 1;",
        ],
        |_| false,
        Some("syntax error"),
    );
}

#[test]
fn arrays_and_grouped_destinations_keep_their_implicit_net_operands() {
    as_icarus(
        "implicit-array-operands",
        &[
            "leaf u[1:0](.p({~x, x}));",
            "wire [1:0] y; and g[1:0](y, ~a, b);",
            "outp u(.p({(x), y}));",
        ],
        |_| true,
        None,
    );
    as_icarus(
        "implicit-packed-replication",
        &["wire b; reg [1:0] n; pair u(.p({n{x, top.b}}));"],
        |_| false,
        None,
    );
}

#[test]
fn a_driven_select_cannot_read_the_value_of_an_implicit_net() {
    as_icarus(
        "implicit-driven-indices",
        &[
            "wire [1:0] w; assign {n, w[n]} = 2'b10;",
            "wire [1:0] w; assign {n, w[n +: 1]} = 2'b10;",
            "wire [1:0] w; outp u(.p({n, w[n]}));",
        ],
        |simulator| simulator == "verilator",
        None,
    );
}

/// A continuous assignment to a packed variable needs a constant select
/// (IEEE 1800-2017 §10.2 Table 10-1), including an output connection
/// (§23.3.3). Check the same policy separately for an array and a string.
#[test]
fn a_continuously_driven_variable_requires_a_fixed_destination() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "driven-variable");
    for (name, body) in [
        ("bit", "logic [3:0] w; assign w[n] = 1'b1;"),
        ("part", "logic [3:0] w; assign w[n +: 2] = 2'b11;"),
        ("concat", "logic [3:0] w; assign {c, w[n]} = 2'b11;"),
        (
            "hierarchy",
            "if (1) begin : s logic [3:0] w; end assign s.w[n] = 1'b1;",
        ),
        ("output", "logic [3:0] w; outl u(.p(w[n]));"),
        ("element", "logic w [0:3]; assign w[n] = 1'b1;"),
        ("byte", "string w; assign w[n] = 8'h41;"),
    ] {
        for (declaration, constant) in [("localparam n = 1;", true), ("logic [1:0] n;", false)] {
            let source = program("", &format!("{declaration} {body}"));
            let found = elaborated(&source, Language::SystemVerilog);
            if constant {
                assert!(found.diagnostics.is_empty(), "{body}: {}", found.render());
            } else {
                let [error] = &found.diagnostics[..] else {
                    panic!("{body}: {}", found.render());
                };
                assert_eq!(error.code, Code::Range, "{body}");
                assert_eq!(found.design.sources().text(error.loc.unwrap()), Some("n"));
            }
            let path = written(&work, name, &source);
            for (simulator, _, version) in &references {
                // Icarus 13.0 aborts even for a constant string byte.
                if *simulator == "iverilog" && name == "byte" {
                    continue;
                }
                let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
                assert_eq!(
                    accepted,
                    constant || *simulator == "verilator",
                    "{declaration} {body}: {simulator} {version}: {stderr}"
                );
            }
        }
    }
}

/// The instance index is a constant that can declare nothing (IEEE 1800
/// §23.6). Icarus reads the undeclared name there as an empty type.
#[test]
fn an_instance_index_declares_no_net_as_verilator_reports() {
    let work = Scratch::new("iapyx-elab", "instance-index");
    for (name, declaration) in [("undeclared", ""), ("declared", "wire x;")] {
        let source = program(
            "",
            &format!(
                r#"{declaration} outl u[1:0](); leaf d(.p(u[$bits(x)].p));
                localparam N = $bits(x); initial $display("N=%0d", N);"#
            ),
        );
        let path = written(&work, name, &source);
        let found = elaborated(&source, Language::SystemVerilog);
        let accepted = !declaration.is_empty();
        assert_eq!(!found.has_errors(), accepted, "{}", found.render());
        assert_eq!(found.design.find("top.x").is_some(), accepted);
        for (simulator, _, version) in references() {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (read, printed) =
                reference_stderr(simulator, &flags, &path, &work.path().join("index.vvp"));
            assert_eq!(
                read,
                accepted || simulator == "iverilog",
                "{name}: {simulator} {version}: {printed}"
            );
            if simulator == "iverilog" {
                assert_eq!(
                    lines(&run_iverilog(&path, work.path(), 0).unwrap()),
                    [if accepted { "N=1" } else { "N=0" }]
                );
            }
        }
    }
}

/// An event or a specparam the module declares later leaves the name to
/// the block, as a later wire does.
#[test]
fn a_later_event_or_specparam_leaves_the_name_to_the_block() {
    let work = Scratch::new("iapyx-elab", "later-event");
    for (name, later) in [
        ("event", "event x;"),
        ("specparam", "specparam [3:0] x = 3;"),
    ] {
        let source = program(
            "",
            &format!(
                r#"if (1) begin : g
                    leaf d(.p(~x));
                    localparam N = $bits(x);
                    if (N == 1) begin : one wire a; end
                    initial $display("N=%0d", N);
                end
                {later}"#
            ),
        );
        let path = written(&work, name, &source);
        let found = elaborated(&source, Language::SystemVerilog);
        assert!(found.diagnostics.is_empty(), "{later}: {}", found.render());
        assert!(is_implicit_wire(&found, "top.g.x"), "{later}");
        assert!(found.design.find("top.g.one.a").is_some(), "{later}");
        for (simulator, _, version) in references() {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (read, printed) =
                reference_stderr(simulator, &flags, &path, &work.path().join("later.vvp"));
            assert!(read, "{later}: {simulator} {version}: {printed}");
            if simulator == "iverilog" {
                assert_eq!(
                    lines(&run_iverilog(&path, work.path(), 0).unwrap()),
                    ["N=1"],
                    "{later}"
                );
            }
        }
    }
}

/// A hierarchical type query and a constant function beside it leave a
/// bound or a packed count that reads a net or a variable nonconstant.
#[test]
fn a_bound_and_a_count_stay_nonconstant_beside_a_constant_operand() {
    let function = "function integer f(input integer a); reg [1:0] r, q; \
                    begin {r, q} = a; f = q; end endfunction";
    let bound = |bound: &str| format!("wire [3:0] w; assign {{n, w[{bound}]}} = 3'b100;");
    let count = |count: &str| {
        format!("outl child(); wire m; {function} leaf u(.p({{({count}){{1'b1}}}}));")
    };
    let refused = [
        bound("n + $bits(top.n):0"),
        bound("0 +: n + $bits(top.n)"),
        count("child.p + f(1)"),
        count("m + f(1)"),
        count("child.p + 1"),
    ];
    let accepted = [
        bound("$bits(top.n):0"),
        bound("0 +: $bits(top.n)"),
        count("f(1)"),
    ];
    for (tag, bodies, accepts) in [
        ("constant-refused", &refused[..], false),
        ("constant-accepted", &accepted[..], true),
    ] {
        let bodies: Vec<&str> = bodies.iter().map(String::as_str).collect();
        let verdict: fn(&str) -> bool = if accepts { |_| true } else { |_| false };
        // Verilog-2005 has no `$bits`.
        as_icarus_in(&[Language::SystemVerilog], tag, &bodies, verdict, None);
    }
}

#[test]
fn type_queries_use_the_implicit_net_in_the_generate_block() {
    let source = program(
        "",
        r#"if (1) begin : g
            leaf u(.p(~x));
            localparam N = $bits(x);
            wire [$bits(x)-1:0] w;
            initial $display("widths %0d %0d %0d", $bits(x), N, $bits(w));
        end
        wire [3:0] x;"#,
    );
    let work = Scratch::new("iapyx-elab", "implicit-widths");
    let path = written(&work, "widths", &source);
    let found = elaborated(&source, Language::SystemVerilog);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(is_implicit_wire(&found, "top.g.x"));
    let w = found.design.object(object(&found, "top.g.w"));
    assert_eq!(found.design.r#type(w.ty).width(), Some(1));
    for (simulator, _, _) in references() {
        if simulator == "iverilog" {
            assert_eq!(
                lines(&run_iverilog(&path, work.path(), 0).unwrap()),
                ["widths 1 1 1"]
            );
        } else {
            let output = run_verilator_as(Some("1800-2017"), &path, work.path(), 0).unwrap();
            assert_eq!(lines(&output), ["widths 4 4 4"]);
        }
    }
}

/// A gate the module declares later leaves the name to the block: both
/// references connect a net and the query reads its one bit.
#[test]
fn a_later_enclosing_gate_leaves_the_name_to_the_block_as_both_references_read_it() {
    let work = Scratch::new("iapyx-elab", "later-gate");
    let block = |rest: &str| {
        program(
            "",
            &format!("wire y; if (1) begin : g leaf u(.p(~x)); {rest} end and x(y, 1'b1, 1'b0);"),
        )
    };
    let query = "localparam N = $bits(x); if (N == 1) begin : one wire a; end \
                 initial $display(\"N=%0d\", N);";
    for (name, language, source) in [
        ("port05", Language::Verilog2005, block("")),
        ("port12", Language::SystemVerilog, block("")),
        ("query", Language::SystemVerilog, block(query)),
    ] {
        let path = written(&work, name, &source);
        let found = elaborated(&source, language);
        assert!(found.diagnostics.is_empty(), "{name}: {}", found.render());
        assert!(is_implicit_wire(&found, "top.g.x"), "{name}");
        for (simulator, _, version) in references() {
            let flags = reference_flags(simulator, language);
            let (read, printed) =
                reference_stderr(simulator, &flags, &path, &work.path().join("gate.vvp"));
            assert!(read, "{name}: {simulator} {version}: {printed}");
            if simulator == "iverilog" && name == "query" {
                assert_eq!(
                    lines(&run_iverilog(&path, work.path(), 0).unwrap()),
                    ["N=1"]
                );
            }
        }
    }
}

/// Any other name the module declares later leaves the block its net too,
/// as Icarus reads it. Verilator finds the later name and refuses it.
#[test]
fn a_later_enclosing_block_or_subroutine_leaves_the_name_to_the_block_as_icarus_reads_it() {
    let bodies = [
        "leaf x(.p(1'b0));",
        "if (1) begin : x wire q; end",
        "initial begin : x end",
        "function x(input a); x = a; endfunction",
        "task x; begin end endtask",
        "genvar x;",
    ]
    .map(|later| format!("if (1) begin : g leaf u(.p(~x)); end {later}"));
    as_icarus(
        "later-names",
        &bodies.each_ref().map(String::as_str),
        |simulator| simulator == "iverilog",
        None,
    );
    as_icarus_in(
        &[Language::SystemVerilog],
        "later-typedef",
        &[
            "if (1) begin : g leaf u(.p($bits(x))); localparam N = $bits(x);
               if (N == 1) begin : one wire a; end wire b; assign b = g.x;
             end typedef logic [7:0] x;",
        ],
        |simulator| simulator == "iverilog",
        Some("Reference to 'x' before declaration"),
    );
}

/// Both references accept a connection to a parameter its own scope
/// declares later. Verilator and iapyx read the parameter, and Icarus warns
/// and connects an undriven net.
#[test]
fn a_connection_reads_a_later_parameter_of_its_scope_as_verilator_does() {
    let bodies = ["p(x)", "p(~x)"].map(|actual| format!("leaf u(.{actual}); localparam x = 1'b1;"));
    let bodies = bodies.each_ref().map(String::as_str);
    as_icarus("later-parameter", &bodies, |_| true, None);

    let shown = "module show(input wire p); initial #1 $display(\"p=%b\", p); endmodule\n\
                 module top; show u(.p(x)); localparam x = 1'b1; endmodule\n";
    let found = elaborated(shown, Language::SystemVerilog);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let x = object(&found, "top.x");
    assert!(matches!(found.design.object(x).kind, ObjKind::Param { .. }));
    let work = Scratch::new("iapyx-elab", "later-parameter-value");
    let path = written(&work, "shown", shown);
    for (simulator, _, _) in references() {
        if simulator == "iverilog" {
            let printed = run_iverilog(&path, work.path(), 0).unwrap();
            assert_eq!(lines(&printed), ["p=z"]);
        } else {
            let printed = run_verilator_as(Some("1800-2017"), &path, work.path(), 0).unwrap();
            assert_eq!(lines(&printed), ["p=1"]);
        }
    }
}

/// A constant count or width out of range is an error in both references,
/// and the values beside it are not.
#[test]
fn both_references_refuse_an_invalid_constant_count_or_width() {
    let language = [Language::SystemVerilog];
    let refused = [
        "pair u(.p({~x, {($bits(x)-2){x}}}));",
        "wire x; leaf u(.p({($bits(x)-1){1'b1}}));",
        "wire [3:0] w; assign {x, w[0 +: $bits(x)-1]} = 2'b10;",
        "wire [3:0] w; leaf u(.p(w[0 +: 0]));",
    ];
    as_icarus_in(&language, "invalid-constants", &refused, |_| false, None);
    as_icarus_in(
        &language,
        "selected-zero-count",
        &["leaf u(.p({x, {($bits(x)-1){x}}[0]}));"],
        |_| false,
        Some("ZEROREPL"),
    );
    let accepted = [
        "pair u(.p({~x, {($bits(x)-1){x}}}));",
        "wire [3:0] w; assign {x, w[0 +: $bits(x)]} = 2'b10;",
        "leaf u(.p({x, {($bits(x)-1){x}}}));",
    ];
    as_icarus_in(&language, "valid-constants", &accepted, |_| true, None);

    let real = [
        "leaf u(.p({1.5{x}}));",
        "wire [3:0] w; assign {x, w[0 +: 1.5]} = 2'b10;",
        "wire [3:0] w; assign {x, w[1.5]} = 2'b10;",
        "wire [3:0] w; assign {x, w[1.5:0]} = 3'b100;",
    ];
    as_icarus("real-positions", &real, |_| false, None);
    let integral = real.map(|body| body.replace("1.5", "1"));
    as_icarus(
        "integral-positions",
        &integral.each_ref().map(String::as_str),
        |_| true,
        None,
    );
}

/// The output of a primitive connected by name needs a constant index, as
/// Icarus reports. Verilator accepts the runtime index.
#[test]
fn a_named_primitive_output_cannot_declare_its_index_as_icarus_reports() {
    let bodies = [".o(w[n]), .i(a)", ".i(a), .o(w[n])"].map(|connections| {
        format!(
            "wire a; wire [1:0] w; inv u({connections}); endmodule \
             primitive inv(o, i); output o; input i; table 0 : 1; 1 : 0; endtable endprimitive \
             module unused;"
        )
    });
    as_icarus(
        "named-primitive",
        &bodies.each_ref().map(String::as_str),
        |simulator| simulator != "iverilog",
        None,
    );
}
