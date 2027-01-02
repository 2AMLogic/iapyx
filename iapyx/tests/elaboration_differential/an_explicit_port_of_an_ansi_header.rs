//! An ANSI-style header may write a port as `direction .name(expr)`, which
//! names the port apart from the object it binds (IEEE 1800 §23.2.2.1/2).
//! Neither pinned reference reads the form, nor a port with an empty pair of
//! parentheses. Icarus Verilog 13.0 reads the header of names that binds the
//! same objects, so elaboration is compared with itself over the two headers
//! and with Icarus Verilog over the second.

use super::*;

/// The body of the module, without the directions of its objects.
const BODY: &str = r#"  wire [7:0] r;
  wire [7:0] s;
  wire c;
  wire [1:0] d;
  assign s = ~r;
  assign c = r[0];
  assign d[1] = r[7];
  initial #1 $display("%m r=%h s=%h c=%b d1=%b", r, s, c, d[1]);
endmodule
"#;

const TOP: &str = r#"module top;
  reg [3:0] lo, hi;
  wire [7:0] q, q2;
  wire [1:0] p, p2;
  leaf u(.LO(lo), .HI(hi), .Q(q), .P(p));
  leaf v(hi, lo, q2, p2);
  initial begin
    lo = 4'h5; hi = 4'hc;
    #2 $display("%m q=%h p=%b q2=%h p2=%b", q, p, q2, p2);
  end
endmodule
"#;

/// Elaboration reads the explicit ports as it reads the ports of the header
/// of names, and Icarus Verilog prints what the bindings of the second give.
/// Verilator refuses both headers as complex ports.
#[test]
fn an_explicit_port_binds_what_the_header_of_names_binds() {
    let ansi = format!(
        "module leaf(input .LO(r[3:0]), input .HI(r[7:4]), output .Q(s), output .P({{c, d[1]}}));\n\
         {BODY}{TOP}"
    );
    let names = format!(
        "module leaf(.LO(r[3:0]), .HI(r[7:4]), .Q(s), .P({{c, d[1]}}));\n  \
         input [7:0] r;\n  output [7:0] s;\n  output c;\n  output [1:0] d;\n{BODY}{TOP}"
    );
    let bound = |program: &str| -> Vec<String> {
        let (errors, found) = errors(program, Language::SystemVerilog).unwrap();
        assert!(errors.is_empty(), "{}", found.render());
        assert!(found.design.is_complete(), "{program}");
        let design = &found.design;
        let mut bound = Vec::new();
        for path in ["top.u", "top.v"] {
            let id = instance_of(&found, path);
            let instance = design.instance(id);
            for (index, port) in design.def(instance.def).ports.iter().enumerate() {
                let inner = design
                    .port_select(id, index)
                    .map_or(port.object_name().to_owned(), |expr| design.expr_text(expr));
                let outer = instance.connections[index].expr.unwrap();
                bound.push(format!(
                    "{path} {} {:?} {inner}={}",
                    port.name,
                    port.direction,
                    design.expr_text(outer)
                ));
            }
            for object in design.objects_of(id) {
                let object = design.object(*object);
                bound.push(format!(
                    "{path}.{} {:?} {} {:?}",
                    object.name,
                    object.kind,
                    design.r#type(object.ty),
                    object.port
                ));
            }
        }
        bound.sort();
        bound
    };
    let found = bound(&ansi);
    assert_eq!(found, bound(&names));
    assert!(found.contains(&"top.u HI Some(Input) r[7:4]=hi".to_owned()));
    assert!(found.contains(&"top.v P Some(Output) {c, d[1]}=p2".to_owned()));

    let work = Scratch::new("iapyx-elab", "explicit-ansi-port");
    for (index, (program, read_by_icarus)) in [(&ansi, false), (&names, true)].iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in references() {
            if simulator == "iverilog" && *read_by_icarus {
                let output = run_iverilog(&source, work.path(), index)
                    .unwrap_or_else(|error| panic!("{version}: {error}"));
                let mut printed = lines(&output);
                printed.sort();
                assert_eq!(
                    printed,
                    [
                        "top q=3a p=11 q2=a3 p2=00",
                        "top.u r=c5 s=3a c=1 d1=1",
                        "top.v r=5c s=a3 c=0 d1=0",
                    ],
                    "{version}"
                );
                continue;
            }
            let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
            let expected = if simulator == "iverilog" {
                "Errors in port declarations."
            } else {
                "Unsupported: complex ports"
            };
            assert!(
                !accepted && printed.contains(expected),
                "{version}: {program}: {printed}"
            );
        }
    }
}

/// Icarus reads these selects in a header of names (§23.2.2.1).
/// A uwire requires one driver per bit (§6.6.2), unlike a resolved wire.
#[test]
fn input_ports_drive_disjoint_parts_of_a_uwire() {
    let work = Scratch::new("iapyx-elab", "uwire-inputs");
    let source = work.path().join("top.sv");
    let references = references();
    for (net, part, actual, conflict) in [
        ("uwire", "1:0", "2'b00", true),
        ("uwire", "0", "1'b0", false),
        ("wire", "1:0", "2'b00", false),
    ] {
        let body =
            format!("{net} [2:0] r; endmodule\nmodule top; leaf u(2'b01, {actual}); endmodule");
        let names = format!("module leaf(.A(r[2:1]), .B(r[{part}])); input {body}");
        let ansi = format!("module leaf(input .A(r[2:1]), input .B(r[{part}])); {body}");
        for program in [&names, &ansi] {
            let errors = errors_without_notes(program, Language::SystemVerilog).unwrap();
            assert_eq!(errors.len(), usize::from(conflict), "{program}: {errors:?}");
            if conflict {
                assert!(errors[0].1.contains("`r[1]` more than one driver"));
            }
        }
        fs::write(&source, &names).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
            if *simulator == "iverilog" {
                assert_eq!(accepted, !conflict, "{version}: {names}: {printed}");
                if conflict {
                    assert!(printed.contains("single driver"), "{version}: {printed}");
                }
            } else {
                assert!(
                    !accepted && printed.contains("Unsupported: complex ports"),
                    "{version}: {printed}"
                );
            }
        }
    }
}

/// Check the parent-side rule on an ordinary inout, which both tools
/// parse. Only Icarus rejects the variable (§23.3.3).
#[test]
fn an_inout_port_requires_a_net_in_the_parent() {
    let work = Scratch::new("iapyx-elab", "inout-net");
    let source = work.path().join("top.sv");
    let references = references();
    for kind in ["logic", "wire"] {
        let program = format!(
            "module leaf(inout x); endmodule\n\
             module top; {kind} a; leaf u(a); endmodule"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog).unwrap();
        assert_eq!(errors.is_empty(), kind == "wire", "{program}: {errors:?}");
        fs::write(&source, &program).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
            assert_eq!(
                accepted,
                kind == "wire" || *simulator == "verilator",
                "{version}: {program}: {printed}"
            );
            if !accepted {
                assert!(printed.contains("Inout port expression"), "{printed}");
            }
        }
    }
}

/// A port with an empty pair of parentheses connects to nothing inside the
/// module. Both references refuse it with a syntax error, in a header of
/// names and in an ANSI-style one, and elaboration reads it.
#[test]
fn a_port_with_an_empty_pair_of_parentheses_is_read_where_the_references_refuse_it() {
    let work = Scratch::new("iapyx-elab", "empty-port-expression");
    for (index, header) in [
        "a, .E(), b); input a; output b;",
        "input a, input .E(), output b);",
    ]
    .iter()
    .enumerate()
    {
        let program = format!(
            "module leaf({header} assign b = ~a; endmodule\n\
             module top; reg x; wire y; leaf u(.a(x), .E(x), .b(y)); endmodule\n"
        );
        assert_eq!(
            errors_without_notes(&program, Language::SystemVerilog).unwrap(),
            [],
            "{program}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in references() {
            let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &source);
            assert!(
                !accepted && printed.contains("syntax error"),
                "{version}: {program}: {printed}"
            );
        }
    }
}
