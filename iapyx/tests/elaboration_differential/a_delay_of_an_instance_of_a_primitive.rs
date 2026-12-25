//! The delay of an instance of a user-defined primitive (#1118): what
//! elaboration and each reference accept of the forms it can be written in.

use super::*;

/// One instantiation statement, and who reads it.
struct Row {
    instances: &'static str,
    languages: &'static [Language],
    icarus: bool,
    verilator: bool,
    /// Whether elaboration reads it without a diagnostic.
    ours: bool,
}

const BOTH: &[Language] = &[Language::Verilog2005, Language::SystemVerilog];
const SV: &[Language] = &[Language::SystemVerilog];

fn row(instances: &'static str, icarus: bool, verilator: bool, ours: bool) -> Row {
    Row {
        instances,
        languages: BOTH,
        icarus,
        verilator,
        ours,
    }
}

/// Where the three differ, the rows of the table of the disagreements say
/// why. Verilator reads without `-Wno-fatal` here: its refusal of an
/// undeclared name is the warning of an implicit net.
#[test]
fn a_delay_of_an_instance_of_a_primitive_is_read_as_recorded() {
    let rows = [
        row("ud #(5) u1 (a, b);", true, true, true),
        row("ud #(3, 4) u1 (a, b), u2 (c, b);", true, true, true),
        row("ud #(1.5, 2) u1 (a, b);", true, true, true),
        row("ud #1 u1 (a, b);", true, true, true),
        row("ud #() u1 (a, b);", true, true, true),
        row("ud #(d) u1 (a, b);", true, true, true),
        row("ud #(d+1, d) u1 (a, b);", true, true, true),
        row(
            "genvar g; for (g = 0; g < 2; g = g + 1) begin : blk ud #(g+1) u (a, b); end",
            true,
            true,
            true,
        ),
        row("ud #(3, 4) (a, b);", true, false, true),
        row("ud #1 (a, b);", true, false, true),
        row("ud #d u1 (a, b);", false, true, true),
        row("ud #(1:2:3) u1 (a, b);", false, false, true),
        row("ud #(1:2:3, 4) u1 (a, b);", false, false, true),
        row("ud #nosuch u1 (a, b);", false, false, false),
        row("ud #(nosuch) u1 (a, b);", false, false, false),
        row("ud #(1, 2, 3) u1 (a, b);", false, false, false),
        row("ud #(.a(1)) u1 (a, b);", true, false, false),
        Row {
            languages: SV,
            ..row("ud #(int) u1 (a, b);", false, true, false)
        },
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "delay-of-a-primitive-instance");
    let mut failures = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let program = format!(
            "primitive ud (o, i);\n  output o;\n  input i;\n  \
             table 0 : 1; 1 : 0; endtable\nendprimitive\n\
             module top;\n  parameter d = 2;\n  wire a, c;\n  reg b;\n  {}\nendmodule\n",
            row.instances
        );
        for &language in row.languages {
            let name = match language {
                Language::Verilog2005 => format!("case{index}.v"),
                Language::SystemVerilog => format!("case{index}.sv"),
            };
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render(&name));
            let found = elaborate(vec![SourceFile::new(&name, parsed)], None);
            assert_eq!(
                found.diagnostics.is_empty(),
                row.ours,
                "{}: {}",
                row.instances,
                found.render()
            );
            let source = work.path().join(&name);
            fs::write(&source, &program).expect("the source");
            for (simulator, _, version) in &references {
                let expected = match *simulator {
                    "iverilog" => row.icarus,
                    _ => row.verilator,
                };
                let mut flags = reference_flags(simulator, language);
                flags.retain(|&flag| flag != "-Wno-fatal");
                let model = work.path().join(format!("case{index}.vvp"));
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if accepted != expected {
                    failures.push(format!(
                        "{simulator} {version} reads `{}` ({language:?}) otherwise than \
                         recorded: {printed}",
                        row.instances
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
