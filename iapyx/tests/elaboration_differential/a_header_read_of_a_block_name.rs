//! A header of a function reads the name of a block of its body (#1038).

use super::*;

/// The header of a function reads the names the scope of its body declares
/// as a statement of the body does, so the name of a block of the body
/// hides a parameter of the module of the same name there too (IEEE
/// 1800-2017 §3.13 f), §23.9)): the default of an argument, the range of an
/// argument the header writes, the range of a port the body declares and
/// the range of the type the function returns are each an error at the
/// name, whether a constant expression or a process calls the function,
/// and so is the default of an argument of a task a process calls. Both
/// references refuse each program, Icarus Verilog 13.0 alone reading the
/// range of the return type. A name in the index of a select is read as any
/// other. A block nested in a named block is a name of
/// that block, and the header reads the parameter of the module, as the
/// three of them read it.
#[test]
fn a_header_read_of_the_name_of_a_block_of_the_body_names_the_block_whichever_the_caller() {
    use Language::{SystemVerilog, Verilog2005};
    const BOTH: &[Language] = &[Verilog2005, SystemVerilog];
    const SV: &[Language] = &[SystemVerilog];
    const NO_VALUE: &str = "Found definition of 'W' as a BEGIN but expected a variable";
    // Each caller of a function: its kind, 0 for a constant expression and
    // 1 for a process, with what iapyx says of the read, which the
    // constant-function reader and elaboration word apart.
    const CALLERS: &[(usize, &str, &str)] = &[
        (0, "localparam P = {call};", "names a block, not a value"),
        (
            1,
            "integer p; initial p = {call};",
            "names a block and cannot be used as a value",
        ),
    ];
    const TASK: &[(usize, &str, &str)] = &[(
        1,
        "initial {call};",
        "names a block and cannot be used as a value",
    )];
    // The block the body declares, directly in the scope of the function
    // as IEEE 1800 writes it, and inside a `begin ... end` without a name,
    // which opens no scope (§9.3.4), as Verilog-2005 reads a body of one
    // statement. `{NAMED}` ends where the statement of the body begins.
    const NAMED: &str = "integer r;\n    begin : W r = 1; end\n    ";
    const WRAPPED: &str = "integer r;\n    begin begin : W r = 1; end ";
    // The subroutine, the languages the program is read as, its call, who
    // calls it, and what Icarus Verilog 13.0 refuses a constant call and a
    // call a process makes with, `None` where it reads the program.
    let cases = [
        (
            format!(
                "function automatic integer f(input integer k = W);\n    {NAMED}f = k;\n  \
                 endfunction"
            ),
            SV,
            "f()",
            CALLERS,
            [
                Some("Unable to bind parameter `W' in `top.f'"),
                Some("Unable to bind wire/reg/memory `W' in `top.f'"),
            ],
        ),
        (
            format!(
                "function automatic integer f(input [W-1:0] n);\n    {WRAPPED}f = 0; end\n  \
                 endfunction"
            ),
            BOTH,
            "f(1)",
            CALLERS,
            [
                Some("Unable to bind parameter `W' in `top.f'"),
                Some("Unable to bind parameter `W' in `top.f'"),
            ],
        ),
        (
            format!(
                "function automatic integer f(input logic [W-1:0] n);\n    {NAMED}f = 0;\n  \
                 endfunction"
            ),
            SV,
            "f(1)",
            CALLERS,
            [
                Some("Unable to bind parameter `W' in `top.f'"),
                Some("Unable to bind parameter `W' in `top.f'"),
            ],
        ),
        (
            format!(
                "function automatic integer f;\n    input [W-1:0] n;\n    {WRAPPED}f = 0; end\n  \
                 endfunction"
            ),
            BOTH,
            "f(1)",
            CALLERS,
            [
                Some("Unable to bind parameter `W' in `top.f'"),
                Some("Unable to bind parameter `W' in `top.f'"),
            ],
        ),
        (
            format!(
                "function automatic integer f;\n    input logic [W-1:0] n;\n    {NAMED}f = 0;\n  \
                 endfunction"
            ),
            SV,
            "f(1)",
            CALLERS,
            [
                Some("Unable to bind parameter `W' in `top.f'"),
                Some("Unable to bind parameter `W' in `top.f'"),
            ],
        ),
        // Icarus Verilog 13.0 reads the range of the return type.
        (
            format!(
                "function automatic [W-1:0] f;\n    input n;\n    {WRAPPED}f = n; end\n  \
                 endfunction"
            ),
            BOTH,
            "f(1)",
            CALLERS,
            [None, None],
        ),
        (
            format!(
                "function automatic logic [W-1:0] f(input int n);\n    {NAMED}f = n;\n  \
                 endfunction"
            ),
            SV,
            "f(1)",
            CALLERS,
            [None, None],
        ),
        (
            format!("task automatic t(input integer k = W);\n    {NAMED}endtask"),
            SV,
            "t()",
            TASK,
            [None, Some("Unable to bind wire/reg/memory `W' in `top.t'")],
        ),
        // The index of a select is a name the header reads too.
        (
            format!(
                "localparam [15:0] V = 16'h1234;\n  function automatic integer f(input integer k = V[W]);\n    {NAMED}f = k;\n  \
                 endfunction"
            ),
            SV,
            "f(1)",
            CALLERS,
            [Some("Unable to bind parameter `W' in `top.f'"), Some("Unable to bind wire/reg/memory `W' in `top.f'")],
        ),
        (
            format!(
                "localparam [15:0] V = 16'h1234;\n  function automatic integer f(input logic [V[W]:0] n);\n    {NAMED}f = 0;\n  \
                 endfunction"
            ),
            SV,
            "f(1)",
            CALLERS,
            [Some("Unable to bind parameter `W' in `top.f'"), Some("Unable to bind parameter `W' in `top.f'")],
        ),
        (
            format!(
                "localparam [15:0] V = 16'h1234;\n  function automatic integer f;\n    input logic [V[W]:0] n;\n    {NAMED}f = 0;\n  \
                 endfunction"
            ),
            SV,
            "f(1)",
            CALLERS,
            [Some("Unable to bind parameter `W' in `top.f'"), Some("Unable to bind parameter `W' in `top.f'")],
        ),
        (
            format!(
                "localparam [15:0] V = 16'h1234;\n  function automatic logic [V[W]:0] f(input int n);\n    {NAMED}f = n;\n  \
                 endfunction"
            ),
            SV,
            "f(1)",
            CALLERS,
            [None, None],
        ),
    ];
    let program = |subroutine: &str, caller: &str, call: &str| {
        format!(
            "module top;\n  localparam W = 9;\n  {subroutine}\n  {}\nendmodule\n",
            caller.replace("{call}", call)
        )
    };
    let references = references();
    let work = Scratch::new("iapyx-elab", "header-block-name");
    let mut failures = Vec::new();
    for (index, (subroutine, languages, call, callers, icarus)) in cases.iter().enumerate() {
        for language in *languages {
            for (kind, caller, read) in callers.iter() {
                let source = program(subroutine, caller, call);
                let at = format!("case {index}, read as {language:?}, `{caller}`");
                let error = format!("`W` {read}");
                match ours(&source, *language) {
                    Err(reported) if reported.contains(&error) => {}
                    outcome => failures.push(format!("{at}: wanted `{error}`, iapyx: {outcome:?}")),
                }
                let ending = match language {
                    Verilog2005 => "v",
                    SystemVerilog => "sv",
                };
                let path = work.path().join(format!("case{index}-{kind}.{ending}"));
                let model = work.path().join(format!("case{index}-{kind}.vvp"));
                fs::write(&path, &source).expect("the source");
                for (simulator, _, version) in &references {
                    let flags = reference_flags(simulator, *language);
                    let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                    if *simulator == "iverilog" {
                        match (icarus[*kind], accepted) {
                            (Some(wanted), false) if printed.contains(wanted) => {}
                            (None, true) => {}
                            _ => failures.push(format!(
                                "{at}, {simulator} {version}: accepted {accepted}, printed \
                                 {printed:?}, wanted {:?}",
                                icarus[*kind]
                            )),
                        }
                    } else if accepted || !printed.contains(NO_VALUE) {
                        failures.push(format!(
                            "{at}, {simulator} {version}: accepted {accepted}, printed \
                             {printed:?}, wanted `{NO_VALUE}`"
                        ));
                    }
                }
            }
        }
    }
    // A block nested in a named block is a name of that block: a range and
    // a default of the header read the parameter of the module, and the
    // three of them read the program.
    let controls = [
        (
            "function automatic integer f(input [W-1:0] n);\n    integer r;\n    \
             begin begin : a begin : W r = 1; end end f = 0; end\n  endfunction"
                .to_owned(),
            BOTH,
            "f(1)",
            "localparam P = {call};",
        ),
        (
            "function automatic integer f(input [W-1:0] n, input integer k = W);\n    \
             integer r;\n    begin : a begin : W r = 1; end end\n    f = $bits(n) + k;\n  \
             endfunction"
                .to_owned(),
            SV,
            "f(0)",
            "localparam P = {call};",
        ),
        (
            "function automatic integer f(input [W-1:0] n, input integer k = W);\n    \
             integer r;\n    begin : a begin : W r = 1; end end\n    f = $bits(n) + k;\n  \
             endfunction"
                .to_owned(),
            SV,
            "f(0)",
            "integer p; initial p = {call};",
        ),
    ];
    for (index, (subroutine, languages, call, caller)) in controls.iter().enumerate() {
        for language in *languages {
            let source = program(subroutine, caller, call);
            let at = format!("control {index}, read as {language:?}, `{caller}`");
            if let Err(reported) = ours(&source, *language) {
                failures.push(format!("{at}: iapyx refuses: {reported}"));
            }
            let ending = match language {
                Verilog2005 => "v",
                SystemVerilog => "sv",
            };
            let path = work.path().join(format!("control{index}.{ending}"));
            let model = work.path().join(format!("control{index}.vvp"));
            fs::write(&path, &source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, *language);
                let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                if !accepted {
                    failures.push(format!("{at}, {simulator} {version}: refused {printed:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
