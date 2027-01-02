//! The `iapyx` command, run as a process: the exit status that tells an
//! accepted design from a rejected one and from one that waits on a
//! construct iapyx does not read yet, the options that reach the
//! preprocessor and the elaborator, and the stage a run stops after.

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

use std::fs;
use std::process::Command;

use oracle_scratch::Scratch;

/// No error.
const ACCEPTED: i32 = 0;
/// Errors, none of them a construct iapyx does not read yet.
const REJECTED: i32 = 1;
/// A command line the command cannot read.
const USAGE: i32 = 2;
/// At least one error is a construct iapyx does not read yet.
const UNSUPPORTED: i32 = 3;

const EMPTY_MODULE: &str = "module top;\nendmodule\n";
/// Nothing declares `x`, and a procedural assignment declares no net
/// (IEEE 1364-2005 §4.5).
const UNDECLARED: &str = "module top;\n  initial x = 1;\nendmodule\n";
/// A covergroup (IEEE 1800 clause 19), which elaboration does not read.
const COVERGROUP: &str = "module top;\n  covergroup cg;\n  endgroup\nendmodule\n";

/// What one run of the command did.
struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn lines(&self) -> Vec<&str> {
        self.stderr.lines().collect()
    }
}

/// The source files of one test, in a directory of their own.
struct Sources(Scratch);

impl Sources {
    fn new(tag: &str) -> Sources {
        Sources(Scratch::new("iapyx-cli", tag))
    }

    fn write(&self, name: &str, text: &str) -> &Sources {
        let path = self.0.path().join(name);
        fs::create_dir_all(path.parent().expect("a file has a directory"))
            .expect("the directory is created");
        fs::write(&path, text).expect("the file is written");
        self
    }

    /// Runs the command in the directory, so a diagnostic names a file as
    /// the command line does.
    fn iapyx(&self, arguments: &[&str]) -> Run {
        let output = Command::new(env!("CARGO_BIN_EXE_iapyx"))
            .args(arguments)
            .current_dir(self.0.path())
            .output()
            .expect("the command runs");
        Run {
            status: output.status.code().expect("the command exits"),
            stdout: String::from_utf8(output.stdout).expect("stdout is UTF-8"),
            stderr: String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        }
    }
}

#[test]
fn a_design_without_an_error_is_accepted_and_nothing_is_printed() {
    let sources = Sources::new("accepted");
    sources.write("top.sv", "module top;\n  wire w;\nendmodule\n");
    let run = sources.iapyx(&["top.sv"]);
    assert_eq!(
        (run.status, run.stdout.as_str(), run.stderr.as_str()),
        (ACCEPTED, "", "")
    );
}

/// The dimension of a query in an omitted default is the argument before it,
/// and the module's `a` of the same name is not read. A call that is typed
/// but not run gives the same answer whether the operand makes the call
/// or a function it calls forwards the argument.
#[test]
fn an_array_query_in_an_omitted_default_uses_the_computed_dimension() {
    let sources = Sources::new("default-dimension");
    let mut cases = Vec::new();
    let (a_is_read, x_is_read) = (Some("`a` is a variable"), Some("`x` is a variable"));
    for (call, evaluated) in [
        ("f", a_is_read),
        ("forward", a_is_read),
        ("twice", a_is_read),
        ("assigned", a_is_read),
        ("nested", x_is_read),
    ] {
        cases.extend([
            // A type query and an untaken arm need the type of the call,
            // and the dimension an argument selects decides nothing in it.
            (format!("$bits({call}(1 + 1))"), None),
            (format!("$bits({call}(2 - 2))"), None),
            (format!("1 ? 9 : {call}(1 + 1)"), None),
            (format!("1 ? 9 : {call}(2 - 2)"), None),
            // The default of a call in a skipped operand shall be a constant
            // expression, as that of an evaluated call (§13.4.3).
            (format!("0 && {call}(1 + 1)"), evaluated),
            (format!("0 && {call}(2)"), evaluated),
            (format!("{call}(1 + 1)"), evaluated),
        ]);
    }
    for call in ["guarded", "forward_guarded"] {
        cases.push((format!("0 && {call}(2 - 2)"), a_is_read));
        cases.push((format!("$bits({call}(2 - 2))"), None));
    }
    // A skipped operand binds the argument to check what the body reads.
    // Selecting dimension zero in the body gives 'x without a diagnostic.
    for call in ["in_body", "forward_in_body"] {
        cases.extend([
            (format!("0 && {call}(1 + 1)"), None),
            (format!("0 && {call}(2)"), None),
            (format!("0 && {call}(2 - 2)"), None),
            (format!("0 && {call}(0)"), None),
        ]);
    }
    cases.push(("0 && guarded_in_body(2 - 2)".to_owned(), None));
    for (initializer, diagnostic) in cases {
        sources.write(
            "top.sv",
            &format!(
                "module top; localparam int a = 1; int q[3][4];
                 function automatic int f(input int a, input int b = $size(q, a));
                   return b;
                 endfunction
                 function automatic int forward(input int x); return f(x); endfunction
                 function automatic int twice(input int x); return forward(x); endfunction
                 function automatic int assigned(input int x);
                   int y; y = f(x); return y;
                 endfunction
                 function automatic int nested(input int x, input int y = f(x));
                   return y;
                 endfunction
                 function automatic int guarded(input int a, input int b = a ? $size(q, a) : 1);
                   return b;
                 endfunction
                 function automatic int forward_guarded(input int x);
                   return guarded(x);
                 endfunction
                 function automatic int in_body(input int x); return $size(q, x); endfunction
                 function automatic int forward_in_body(input int x); return in_body(x); endfunction
                 function automatic int guarded_in_body(input int x);
                   return x ? $size(q, x) : 1;
                 endfunction
                 localparam int Q = {initializer};
                 endmodule"
            ),
        );
        let run = sources.iapyx(&["--top", "top", "top.sv"]);
        if let Some(message) = diagnostic {
            assert_eq!(run.status, REJECTED, "{initializer}: {}", run.stderr);
            assert!(
                run.stderr.contains(message),
                "{initializer}: {}",
                run.stderr
            );
        } else {
            assert_eq!(
                (run.status, run.stderr.as_str()),
                (ACCEPTED, ""),
                "{initializer}"
            );
        }
    }
}

#[test]
fn an_error_in_the_source_is_rejected_at_its_file_line_and_column() {
    let sources = Sources::new("rejected");
    sources.write("top.sv", UNDECLARED);
    let run = sources.iapyx(&["top.sv"]);
    assert_eq!(run.status, REJECTED, "{}", run.stderr);
    assert_eq!(run.stderr, "top.sv:2:11: error: nothing declares `x`\n");
    assert_eq!(run.stdout, "");
}

/// The bounds of a part-select and the width of an indexed one are constant
/// in an assignment target too (IEEE 1800-2017 §11.5.1): the run is
/// rejected with one error at the variable, marked `@` here. These were
/// accepted (#1569). An index and an indexed base may vary.
#[test]
fn a_variable_bound_of_an_assignment_target_is_rejected_at_the_variable() {
    let sources = Sources::new("target-bounds");
    for statement in [
        "v[@d:0] = 1;",
        "v[7:@d] = 1;",
        "v[$clog2(@d):0] = 1;",
        "v[$size(q, @d):0] = 1;",
        "v[d +: $size(q, @d)] = 1;",
        "v[d -: @d] = 1;",
        "v[@d:0] <= 1;",
        "{v[@d:0], v[1]} = 1;",
        "v[d] = 1;",
        "v[d +: 2] = 1;",
        "v[d -: 2] = 1;",
        "v[3:0] = 1;",
    ] {
        let line = format!("  initial {statement}");
        let source = format!(
            "module top;\n  int q[3][4]; int d; logic [7:0] v;\n{}\nendmodule\n",
            line.replace('@', "")
        );
        sources.write("top.sv", &source);
        let run = sources.iapyx(&["top.sv"]);
        let Some(column) = line.find('@').map(|at| at + 1) else {
            assert_eq!(
                (run.status, run.stderr.as_str()),
                (ACCEPTED, ""),
                "{statement}"
            );
            continue;
        };
        assert_eq!(run.status, REJECTED, "{statement}: {}", run.stderr);
        let start = format!("top.sv:3:{column}: error: `d` is a variable: a constant expression");
        assert!(
            run.lines().len() == 1 && run.stderr.starts_with(&start),
            "{statement}: {}",
            run.stderr
        );
    }
}

/// What makes a bound of a target no constant can stand in a function it
/// calls, or past the depth the evaluator reads whole: one error at the
/// variable either way, marked `@` here. A call for an indexed base runs,
/// and may read it.
#[test]
fn a_variable_a_bound_of_a_target_reaches_is_rejected_where_it_is_read() {
    let sources = Sources::new("target-bound-reach");
    let chain = "+0".repeat(200);
    for (body, statement) in [
        ("x + @d", "v[f(0):0] = 1;".to_owned()),
        ("x + @d", "v[2 +: f(0)] = 1;".to_owned()),
        ("x + @d", "v[3 -: f(0)] = 1;".to_owned()),
        ("x + @d", format!("v[f(0){chain}:0] = 1;")),
        ("x + d", "v[f(0) +: 2] = 1;".to_owned()),
        ("x + 2", "v[f(0):0] = 1;".to_owned()),
        ("x", format!("v[@d{chain}:0] = 1;")),
        ("x", format!("v[2 +: @d{chain}] = 1;")),
        ("x", format!("v[2{chain}:0] = 1;")),
        ("x", format!("v[$bits(d)-30{chain}:0] = 1;")),
        ("x", format!("v[d{chain} +: 2] = 1;")),
    ] {
        let marked = format!(
            "module top;\n  int d; logic [7:0] v;\n  \
             function automatic int f(input int x); f = {body}; endfunction\n  \
             initial {statement}\nendmodule\n"
        );
        sources.write("top.sv", &marked.replace('@', ""));
        let run = sources.iapyx(&["top.sv"]);
        let Some(at) = marked.find('@') else {
            assert_eq!(
                (run.status, run.stderr.as_str()),
                (ACCEPTED, ""),
                "{marked}"
            );
            continue;
        };
        let line = marked[..at].matches('\n').count() + 1;
        let column = at - marked[..at].rfind('\n').expect("a line before");
        assert_eq!(run.status, REJECTED, "{marked}{}", run.stderr);
        let start =
            format!("top.sv:{line}:{column}: error: `d` is a variable: a constant expression");
        assert!(
            run.lines().len() == 1 && run.stderr.starts_with(&start),
            "{marked}{}",
            run.stderr
        );
    }
}

/// Empty braces that no unpacked array takes are an error of the design
/// (IEEE 1800-2017 §10.10, §11.4.12; Annex A.8.1, footnote 35): each
/// program parses, and the run is rejected with one error at the braces,
/// the inner ones where braces that have an operand hold them. The first
/// three are the programs of #1473, which were accepted.
#[test]
fn empty_braces_that_no_unpacked_array_takes_are_rejected_at_the_braces() {
    let sources = Sources::new("empty-braces");
    let function = |body: &str| {
        format!(
            "function automatic int f();\n  int x;\n  {body}\nendfunction\n\
             localparam int P = f();"
        )
    };
    for (body, line, column) in [
        ("int z = {};".to_owned(), 2, 9),
        (function("x = {};\n  return x + 1;"), 4, 7),
        (function("return $bits({});"), 4, 16),
        ("logic [7:0] z = {};".to_owned(), 2, 17),
        (function("return {1'b1, {}};"), 4, 17),
    ] {
        let source = format!("module top;\n{body}\nendmodule\n");
        sources.write("top.sv", &source);
        let parsed = sources.iapyx(&["--stop-after", "parsing", "top.sv"]);
        assert_eq!(parsed.status, ACCEPTED, "{source}\n{}", parsed.stderr);
        let run = sources.iapyx(&["top.sv"]);
        assert_eq!(run.status, REJECTED, "{source}\n{}", run.stderr);
        assert_eq!(
            run.stderr,
            format!(
                "top.sv:{line}:{column}: error: `{{}}` is an empty unpacked array concatenation, \
                 which only an assignment to an unpacked array takes: a vector or a string \
                 concatenation has at least one operand\n"
            ),
            "{source}"
        );
        assert_eq!(run.stdout, "");
    }
}

#[test]
fn a_construct_that_is_not_read_yet_is_unsupported_under_its_section() {
    let sources = Sources::new("unsupported");
    sources.write("top.sv", COVERGROUP);
    let run = sources.iapyx(&["top.sv"]);
    assert_eq!(run.status, UNSUPPORTED, "{}", run.stderr);
    let lines = run.lines();
    assert_eq!(lines.len(), 1, "{}", run.stderr);
    assert!(lines[0].starts_with("top.sv:2:3: error: "), "{}", lines[0]);
    assert!(lines[0].ends_with(" [coverage]"), "{}", lines[0]);
}

/// IEEE 1800 §23.4, §24.3, §25.3. Nested programs and full interface
/// semantics remain unsupported.
#[test]
fn nested_declarations_parse_and_modules_elaborate() {
    let sources = Sources::new("nested-declarations");
    sources
        .write(
            "module.sv",
            "module top;\n  module inner;\n    initial $display(\"inner\");\n  endmodule\nendmodule\n",
        )
        .write(
            "instance.sv",
            "module top;\n  module inner;\n    initial $display(\"inner\");\n  endmodule\n  \
             inner i();\nendmodule\n",
        )
        .write(
            "interface.sv",
            "module top;\n  interface inner; endinterface\nendmodule\n",
        )
        .write(
            "program.sv",
            "module top;\n  program inner; initial $display(\"p\"); endprogram\nendmodule\n",
        )
        .write(
            "explicit.sv",
            "module top;\n  program inner; initial $display(\"p\"); endprogram\n  inner i();\nendmodule\n",
        );
    for file in [
        "module.sv",
        "instance.sv",
        "interface.sv",
        "program.sv",
        "explicit.sv",
    ] {
        let parsed = sources.iapyx(&["--stop-after", "parsing", file]);
        assert_eq!(
            (
                parsed.status,
                parsed.stdout.as_str(),
                parsed.stderr.as_str()
            ),
            (ACCEPTED, "", ""),
            "{file}"
        );
        let run = sources.iapyx(&[file]);
        let (what, section) = match file {
            "interface.sv" => (
                "the full semantics of an interface declaration",
                "interfaces",
            ),
            "program.sv" | "explicit.sv" => ("the nested program `inner`", "programs"),
            _ => {
                assert_eq!(run.status, ACCEPTED, "{file}: {}", run.stderr);
                assert!(run.stderr.is_empty(), "{}", run.stderr);
                continue;
            }
        };
        assert_eq!(run.status, UNSUPPORTED, "{file}: {}", run.stderr);
        let lines = run.lines();
        assert_eq!(lines.len(), 1, "{file}: {}", run.stderr);
        assert!(
            lines[0].starts_with(&format!("{file}:2:3: error: {what} (")),
            "{}",
            lines[0]
        );
        assert!(
            lines[0].ends_with(&format!(") is not elaborated yet [{section}]")),
            "{}",
            lines[0]
        );
    }
    // IEEE 1364-2005 nests no module (A.1.4).
    let verilog = sources.iapyx(&["--verilog", "--stop-after", "parsing", "module.sv"]);
    assert_eq!(verilog.status, REJECTED, "{}", verilog.stderr);
}

#[test]
fn malformed_nested_declarations_keep_the_parser_error() {
    let sources = Sources::new("malformed-nested");
    // One missing endmodule makes all following declarations siblings
    // inside the first module. They should not bury the syntax error.
    let mut unclosed = String::from("module first;\n");
    for i in 0..1500 {
        unclosed.push_str(&format!("module m{i}; endmodule\n"));
    }
    for (source, error) in [
        (unclosed.as_str(), "expected `endmodule`"),
        (
            "module top; interface bus; endmodule",
            "expected `endinterface`",
        ),
        (
            "module top; module ; endmodule endmodule",
            "expected a module name",
        ),
        (
            "module top; interface ; endinterface endmodule",
            "expected a module name",
        ),
    ] {
        let run = sources.write("bad.sv", source).iapyx(&["bad.sv"]);
        assert_eq!(run.status, REJECTED);
        assert_eq!(run.lines().len(), 1, "{}", run.stderr);
        assert!(run.stderr.contains(error), "{}", run.stderr);
    }

    // A complete body in the same file still elaborates.
    let mixed = "module ok; module inner; endmodule endmodule : ok\n\
                 module bad; module last; endmodule\n";
    let run = sources.write("mixed.sv", mixed).iapyx(&["mixed.sv"]);
    assert_eq!(run.status, REJECTED, "{}", run.stderr);
    assert_eq!(run.lines().len(), 1, "{}", run.stderr);
    assert!(
        run.stderr.contains("expected `endmodule`"),
        "{}",
        run.stderr
    );
}

fn cast_module(declaration: &str, operand: &str) -> String {
    format!(
        "module top;
  typedef {declaration};
  localparam b_t X = b_t'({operand});
endmodule\n",
    )
}

#[test]
fn a_bit_stream_cast_to_an_unpacked_type_reports_only_the_cast() {
    let sources = Sources::new("bit-stream-cast");
    sources.write("cast.sv", &cast_module("byte b_t[4]", "32'h12345678"));
    // The cast reads the concatenation as a 32-bit vector even though the
    // surrounding assignment expects four array elements (§10.10).
    sources.write(
        "concat.sv",
        &cast_module("byte b_t[4]", "{16'h1234, 16'h5678}"),
    );
    sources.write(
        "struct.sv",
        "module top;
  function automatic int f();
    typedef struct { shortint hi; shortint lo; } s_t;
    s_t s = s_t'(32'h12345678);
    return s.hi;
  endfunction
  localparam int P = f();
endmodule\n",
    );
    for (file, location) in [
        ("cast.sv", "3:22"),
        ("concat.sv", "3:22"),
        ("struct.sv", "4:13"),
    ] {
        assert_only_the_cast_is_unsupported(&sources, file, location);
    }
}

/// The run of `file` waits on one construct alone, the bit-stream cast at
/// `location`, which the typing section reports.
fn assert_only_the_cast_is_unsupported(sources: &Sources, file: &str, location: &str) {
    let run = sources.iapyx(&[file]);
    assert_eq!(run.status, UNSUPPORTED, "{file}: {}", run.stderr);
    assert_eq!(run.lines().len(), 1, "{file}: {}", run.stderr);
    assert!(
        run.stderr
            .starts_with(&format!("{file}:{location}: error: ")),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("bit-stream cast"), "{}", run.stderr);
    assert!(run.stderr.ends_with(" [typing]\n"), "{}", run.stderr);
}

fn assert_only_the_cast_is_rejected(sources: &Sources, source: &str, location: &str) {
    let run = sources.write("cast.sv", source).iapyx(&["cast.sv"]);
    assert_eq!(run.status, REJECTED, "{source}{}", run.stderr);
    assert_eq!(run.lines().len(), 1, "{source}{}", run.stderr);
    assert!(
        run.stderr.starts_with(&format!(
            "cast.sv:{location}: error: a value cannot be cast to"
        )),
        "{source}{}",
        run.stderr
    );
    assert!(!run.stderr.contains(" [typing]"), "{}", run.stderr);
}

/// A cast to `b_t` in a constant function that declares the type: a
/// typedef of a dynamically sized array in the module is reported by
/// elaboration before the cast is read.
fn local_cast_module(declaration: &str, operand: &str, result: &str) -> String {
    format!(
        "module top;
  function automatic int f();
    typedef {declaration};
    b_t b = b_t'({operand});
    return {result};
  endfunction
  localparam int P = f();
endmodule\n",
    )
}

/// A module whose last declaration reads the string parameter `S`, beside
/// an array type of four bytes.
fn string_cast_module(text: &str, declaration: &str) -> String {
    format!(
        "module top;
  typedef byte b_t[4];
  localparam string S = \"{text}\";
  {declaration}
endmodule\n",
    )
}

/// The member `data` of the struct takes what its two fixed bytes leave.
const DYNAMIC_MEMBER: &str = "struct { byte head; byte data[]; byte tail; } b_t";

/// A bit-stream cast whose size a value gives is legal where the stream
/// fits: into a dynamic array, a queue or a struct with one, and from a
/// string (IEEE 1800-2017 §6.24.3). It waits on the evaluator and is no
/// error of the source.
#[test]
fn a_bit_stream_cast_of_a_dynamic_size_reports_only_the_cast() {
    let sources = Sources::new("dynamic-bit-stream-cast");
    for (file, declaration, result) in [
        ("dynamic.sv", "byte b_t[]", "b.size()"),
        ("queue.sv", "byte b_t[$]", "b.size()"),
        ("member.sv", DYNAMIC_MEMBER, "b.data.size()"),
    ] {
        sources.write(
            file,
            &local_cast_module(declaration, "32'h12345678", result),
        );
        assert_only_the_cast_is_unsupported(&sources, file, "4:13");
    }
    sources.write(
        "string.sv",
        &string_cast_module("abcd", "localparam b_t X = b_t'(S);"),
    );
    assert_only_the_cast_is_unsupported(&sources, "string.sv", "4:22");
}

/// A stream the destination cannot take is an error of the source, and
/// nothing is reported as unsupported beside it (IEEE 1800-2017 §6.24.3).
#[test]
fn a_bit_stream_cast_that_cannot_fit_is_rejected() {
    let sources = Sources::new("bit-stream-cast-fit");
    let sized = |declaration, operand, result| local_cast_module(declaration, operand, result);
    let queried = |operand: &str| {
        format!(
            "module top;
  typedef byte b_t[4];
  string s; byte a[4]; int i;
  localparam int P = $bits(b_t'({operand}));
endmodule\n",
        )
    };
    for (source, location) in [
        // An associative array is illegal as a destination.
        (sized("byte b_t[int]", "32'h12345678", "b.size()"), "4:13"),
        // No whole 32-bit element fits.
        (sized("int b_t[]", "16'h1234", "b.size()"), "4:13"),
        // A real is no part of a bit stream.
        (sized("real b_t[]", "64'h12345678", "b.size()"), "4:13"),
        // Even the two fixed members do not fit.
        (sized(DYNAMIC_MEMBER, "8'h12", "b.data.size()"), "4:13"),
        // Three bytes for four elements.
        (
            string_cast_module("abc", "localparam b_t X = b_t'(S);"),
            "4:22",
        ),
        // A type query still checks a stream of known width.
        (queried("{>>{16'h1234}}"), "4:28"),
        (queried("{>>{64'h1234}}"), "4:28"),
        // More bits are known than the target holds, whatever `s` adds.
        (queried("{>>{64'h0, s}}"), "4:28"),
        (queried("{>>{16'h0, {>>{32'h0, s}}}}"), "4:28"),
        // One element, as the select `a[0]` gives.
        (queried("{>>{a with [0]}}"), "4:28"),
        (queried("{>>{a with [i]}}"), "4:28"),
        (queried("{>>{a[0]}}"), "4:28"),
        // The conditional types both arms before reading the selected one.
        (
            "module top;
  function automatic int f();
    typedef int b_t[];
    b_t z;
    b_t b = 1 ? b_t'({>>{16'h1234}}) : z;
    return b.size();
  endfunction
  localparam int P = f();
endmodule\n"
                .to_owned(),
            "5:17",
        ),
    ] {
        assert_only_the_cast_is_rejected(&sources, &source, location);
    }
    for operand in [
        "{>>{32'h1234}}",
        "{>>{s}}",
        "{>>{16'h0, s}}",
        "{>>{a with [0:3]}}",
        "{>>{a with [0:i]}}",
    ] {
        sources.write("fits.sv", &queried(operand));
        assert_only_the_cast_is_unsupported(&sources, "fits.sv", "4:28");
    }
}

/// A stream of unread selections must be able to fill the target with
/// whole elements from within the declared bounds (§11.4.14.4, §6.24.3).
#[test]
fn a_bit_stream_cast_counts_only_attainable_selection_widths() {
    let sources = Sources::new("bit-stream-cast-selections");
    for (operands, bytes, fits) in [
        ("a with [0+:i], b with [0+:j]", 1, false),
        ("{>>{a with [0+:i]}}, b with [0+:j]", 1, false),
        ("a with [0+:i], b with [0+:j]", 2, true),
        ("a with [0+:i], b with [0+:j]", 3, true),
        ("c with [0:i]", 4, false),
        ("c with [0:i]", 2, true),
    ] {
        let source = format!(
            "module top;
  typedef byte b_t[{bytes}];
  shortint a[4]; bit [23:0] b[4]; int i, j; byte c[2];
  localparam int P = $bits(b_t'({{>>{{{operands}}}}}));
endmodule\n"
        );
        if fits {
            sources.write("cast.sv", &source);
            assert_only_the_cast_is_unsupported(&sources, "cast.sv", "4:28");
        } else {
            assert_only_the_cast_is_rejected(&sources, &source, "4:28");
        }
    }
}

/// What a struct holds in a dynamically sized member comes with its fixed
/// members: no selected element gives no bit, and each one gives its header
/// (§11.4.14.4, §6.24.3).
#[test]
fn a_bit_stream_cast_counts_a_payload_only_beside_its_header() {
    let sources = Sources::new("bit-stream-cast-payload");
    let selected = "p with [0+:i]";
    for (payload, operand, bytes, fits) in [
        ("string data", selected, 1, false),
        ("string data", "{>>{p with [0+:i]}}", 1, false),
        ("string data", "q with [0+:i]", 1, false),
        ("string data", selected, 2, true),
        ("string data", selected, 3, true),
        ("string data", "q with [0+:i]", 2, true),
        // One element holds one `int` at most, beside its two bytes.
        ("int data[$:0]", selected, 4, true),
        ("int data[$:0]", selected, 6, true),
        ("longint data[$:0]", selected, 18, false),
        ("longint data[$:0]", selected, 20, true),
    ] {
        let source = format!(
            "module top;
  typedef byte b_t[{bytes}];
  function automatic int f(int i);
    typedef struct {{ shortint header; {payload}; }} pkt_t;
    pkt_t p[4], q[$];
    return $bits(b_t'({{>>{{{operand}}}}}));
  endfunction
  localparam int P = f(0);
endmodule\n"
        );
        if fits {
            sources.write("cast.sv", &source);
            assert_only_the_cast_is_unsupported(&sources, "cast.sv", "6:18");
        } else {
            assert_only_the_cast_is_rejected(&sources, &source, "6:18");
        }
    }
}

/// A conditional has the type of its first arm and the value of either, so
/// a queue it gives can be longer than the bound of that type (§11.4.11).
/// A cast to the type of an arm discards the excess (§7.10.5).
#[test]
fn a_bit_stream_cast_counts_the_queue_of_either_arm() {
    let sources = Sources::new("bit-stream-cast-arms");
    for (operand, fits) in [
        ("0 ? A : B", true),
        ("1 ? B : A", true),
        ("1 ? A : B", false),
        ("0 ? B : A", false),
        ("0 ? A : C", false),
        ("0 ? A : 0 ? C : B", true),
        ("0 ? (1 ? A : C) : B", true),
        ("(A : 0 ? A : B : A)", true),
        ("0 ? D : E", true),
        ("const'(0 ? A : B)", true),
        ("const'(1 ? B : A)", true),
        ("const'(1 ? A : B)", false),
        ("type(A)'(0 ? A : B)", false),
        ("const'(type(A)'(0 ? A : B))", false),
    ] {
        let source = format!(
            "module top;
  function automatic int f();
    typedef struct {{ byte header[3]; byte data[]; }} b_t;
    byte A[$:1] = '{{1}}, B[$] = '{{7, 8, 9, 10}}, C[$:1] = '{{2}};
    byte D[1][$:1] = '{{'{{1}}}}, E[1][$] = '{{'{{1, 2, 3}}}};
    b_t b = b_t'({{>>{{{operand}}}}});
    return b.data.size();
  endfunction
  localparam int P = f();
endmodule\n"
        );
        if fits {
            sources.write("cast.sv", &source);
            assert_only_the_cast_is_unsupported(&sources, "cast.sv", "6:13");
        } else {
            assert_only_the_cast_is_rejected(&sources, &source, "6:13");
        }
    }
}

/// An indexed range starting outside the array can contribute zero elements.
/// A nonzero count fails at the range before the cast can be reported.
#[test]
fn a_bit_stream_cast_checks_the_selected_elements_of_a_with_range() {
    let sources = Sources::new("bit-stream-cast-empty-range");
    for (range, indices) in [("4+:n", "[4:4]"), ("-1-:n", "[-1:-1]")] {
        let module = |count| {
            format!(
                "module top;
  function automatic int f(int n);
    typedef byte b_t[2];
    byte a[4] = '{{1, 2, 3, 4}};
    b_t b = b_t'({{>>{{16'h5, a with [{range}]}}}});
    return b[0];
  endfunction
  localparam int P = f({count});
endmodule\n"
            )
        };
        sources.write("empty.sv", &module(0));
        assert_only_the_cast_is_unsupported(&sources, "empty.sv", "5:13");
        let run = sources.write("bad.sv", &module(1)).iapyx(&["bad.sv"]);
        assert_eq!(run.status, REJECTED, "{}", run.stderr);
        assert_eq!(run.lines().len(), 1, "{}", run.stderr);
        assert!(
            run.stderr.contains(&format!("this one names `{indices}`")),
            "{}",
            run.stderr
        );
    }
}

/// A module with a cast of the call `g()` in a constant expression, where
/// `g` returns `value` of type `ty`. The declaration stands on line 8.
fn operand_call_module(ty: &str, value: &str, declaration: &str) -> String {
    format!(
        "module top;
  typedef byte b_t[4]; typedef b_t c_t;
  int runtime_value;
  function automatic {ty} g();
    return {value};
  endfunction
  localparam b_t z = '{{1, 2, 3, 4}};
  {declaration}
endmodule\n",
    )
}

/// An operator types its operands before it reads them. What the value of a
/// cast shows is reported all the same: the size of a string that does not
/// fit and a read that is no constant are errors of the source, and the
/// cast is unsupported only where nothing else is wrong with it.
#[test]
fn a_bit_stream_cast_under_an_operator_reports_what_its_value_shows() {
    let sources = Sources::new("bit-stream-cast-operators");
    for (declaration, column) in [
        ("localparam b_t X = 1 ? b_t'(g()) : z;", 26),
        ("localparam b_t X = 0 ? z : b_t'(g());", 30),
        ("localparam b_t X = 1'bx ? z : b_t'(g());", 33),
        ("localparam int X = b_t'(g()) == z;", 22),
        ("localparam int X = z !== b_t'(g());", 28),
        // An equivalent array cast or a const cast reads the inner cast.
        // Only the inner cast or the offending read in g is reported.
        ("localparam c_t X = c_t'(b_t'(g()));", 27),
        ("localparam b_t X = const'(b_t'(g()));", 29),
        // The type of the parameter is read first, and its value after it.
        ("localparam X = b_t'(g()) == z;", 18),
        ("localparam int X = (1 ? b_t'(g()) : z) == z;", 27),
        ("localparam b_t X = (z : b_t'(g()) : z);", 27),
        ("localparam int X = 1 inside {b_t'(g())};", 32),
        ("localparam int X = b_t'(g()).sum();", 22),
        ("localparam int X = {>>{b_t'(g())}};", 26),
        ("if (b_t'(g()) == z) begin : named wire w; end", 7),
        (
            "function automatic int f(); b_t y; b_t b = 1 ? b_t'(g()) : y; return b[0]; \
             endfunction localparam int X = f();",
            50,
        ),
        (
            "function automatic int f(); case (b_t'(g()) == z) 1: return 1; \
             default: return 0; endcase endfunction localparam int X = f();",
            37,
        ),
    ] {
        let rejected = |source: String, start: &str| {
            let run = sources.write("cast.sv", &source).iapyx(&["cast.sv"]);
            assert_eq!(run.status, REJECTED, "{source}{}", run.stderr);
            assert_eq!(run.lines().len(), 1, "{source}{}", run.stderr);
            assert!(
                run.stderr.starts_with(&format!("cast.sv:{start}")),
                "{source}{}",
                run.stderr
            );
        };
        rejected(
            operand_call_module("string", "\"abc\"", declaration),
            &format!("8:{column}: error: a value cannot be cast to"),
        );
        rejected(
            operand_call_module("int", "runtime_value", declaration),
            "5:12: error: `runtime_value` is a variable",
        );
        for (ty, value) in [("string", "\"abcd\""), ("int", "42")] {
            sources.write("fits.sv", &operand_call_module(ty, value, declaration));
            assert_only_the_cast_is_unsupported(&sources, "fits.sv", &format!("8:{column}"));
        }
    }
}

/// A cast that is typed and not run stays unsupported, and the string it
/// would read is not counted: its function does not run. An error of the
/// source in the same expression is the one report.
#[test]
fn a_bit_stream_cast_that_is_not_run_reads_no_operand() {
    let sources = Sources::new("bit-stream-cast-unread");
    for (declaration, location) in [
        ("localparam b_t X = 1 ? z : b_t'(g());", "8:30"),
        ("localparam int X = 1 || b_t'(g()) == z;", "8:27"),
        ("localparam int X = $bits(b_t'(g()));", "8:28"),
        ("localparam int X = $bits(1 ? b_t'(g()) : z);", "8:32"),
        ("localparam int X = $bits(c_t'(b_t'(g())));", "8:33"),
        ("localparam b_t X = 0 ? const'(b_t'(g())) : z;", "8:33"),
    ] {
        for value in ["\"abc\"", "\"abcd\""] {
            sources.write(
                "cast.sv",
                &operand_call_module("string", value, declaration),
            );
            assert_only_the_cast_is_unsupported(&sources, "cast.sv", location);
        }
    }
    for (declaration, location) in [
        // The body of `g` is checked, though the arm is not selected.
        ("localparam b_t X = 1 ? z : b_t'(g());", "5:12"),
        // No operator takes an array and an integer.
        ("localparam int X = b_t'(g()) + 1;", "8:22"),
    ] {
        let source = operand_call_module("int", "runtime_value", declaration);
        let run = sources.write("cast.sv", &source).iapyx(&["cast.sv"]);
        assert_eq!(run.status, REJECTED, "{source}{}", run.stderr);
        assert_eq!(run.lines().len(), 1, "{source}{}", run.stderr);
        assert!(
            run.stderr
                .starts_with(&format!("cast.sv:{location}: error: ")),
            "{source}{}",
            run.stderr
        );
    }
}

/// The length of a dynamic array depends on the value being cast. Its
/// left bound needs only the type (§20.7).
#[test]
fn a_query_reads_a_bit_stream_cast_only_when_it_needs_the_length() {
    let sources = Sources::new("bit-stream-cast-query");
    for (query, column) in [("size", 18), ("high", 18), ("right", 19), ("left", 18)] {
        let module = |text: &str| {
            format!(
                "module top;
  function automatic string g();
    return \"{text}\";
  endfunction
  function automatic int f();
    typedef int b_t[];
    return ${query}(b_t'(g()));
  endfunction
  localparam int P = f();
endmodule\n"
            )
        };
        let at = format!("7:{column}");
        sources.write("query.sv", &module("abcd"));
        assert_only_the_cast_is_unsupported(&sources, "query.sv", &at);
        if query == "left" {
            sources.write("query.sv", &module("abc"));
            assert_only_the_cast_is_unsupported(&sources, "query.sv", &at);
        } else {
            assert_only_the_cast_is_rejected(&sources, &module("abc"), &at);
        }
    }
}

/// A function under a fixed-size query is checked even though it never runs.
#[test]
fn a_bit_stream_cast_in_a_type_query_checks_the_call_body() {
    let sources = Sources::new("bit-stream-cast-body");
    let declaration = "localparam int X = $bits(b_t'(g()));";
    let source = operand_call_module("string", "1.25", declaration);
    let run = sources.write("body.sv", &source).iapyx(&["body.sv"]);
    assert_eq!(run.status, REJECTED, "{}", run.stderr);
    assert_eq!(run.lines().len(), 1, "{}", run.stderr);
    assert!(
        run.stderr.starts_with("body.sv:5:12: error: "),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("string"), "{}", run.stderr);
    assert!(run.stderr.contains("real"), "{}", run.stderr);
}

/// The return type of `g` supplies the width in both forms. A constant
/// initializer also needs its value, so an illegal read in `g` is the
/// diagnostic even though the evaluator cannot perform the cast.
#[test]
fn a_bit_stream_cast_checks_its_constant_operand() {
    let sources = Sources::new("bit-stream-cast-operand");
    for operand in ["g()", "{>>{g()}}", "forward()", "{>>{forward()}}"] {
        let module = |value: &str| {
            format!(
                "module top;
  int runtime_value;
  function automatic int g();
    return {value};
  endfunction
  function automatic int forward();
    return g();
  endfunction
  function automatic int f();
    typedef byte b_t[];
    b_t b = b_t'({operand});
    return b.size();
  endfunction
  localparam int P = f();
endmodule\n",
            )
        };
        let run = sources
            .write("read.sv", &module("runtime_value"))
            .iapyx(&["read.sv"]);
        assert_eq!(run.status, REJECTED, "{operand}: {}", run.stderr);
        assert_eq!(run.lines().len(), 1, "{operand}: {}", run.stderr);
        assert!(
            run.stderr
                .starts_with("read.sv:4:12: error: `runtime_value` is a variable"),
            "{operand}: {}",
            run.stderr
        );
        sources.write("constant.sv", &module("42"));
        assert_only_the_cast_is_unsupported(&sources, "constant.sv", "11:13");
    }
}

/// A string cast to an integral type is no bit-stream cast to an unpacked
/// type: it is evaluated (IEEE 1800-2017 §6.24.1).
#[test]
fn a_string_cast_to_an_integral_type_is_accepted() {
    let sources = Sources::new("string-integral-cast");
    let source = string_cast_module("abcd", "localparam int X = int'(S);");
    let run = sources.write("string.sv", &source).iapyx(&["string.sv"]);
    assert_eq!(run.status, ACCEPTED, "{source}{}", run.stderr);
    assert_eq!(run.stderr, "");
}

#[test]
fn a_cast_to_an_invalid_target_or_from_an_invalid_operand_is_rejected() {
    let sources = Sources::new("cast-types");
    for (declaration, operand, status) in [
        ("real b_t[1]", "64'h12345678", REJECTED),
        ("byte b_t[4]", "16'h1234", REJECTED),
        ("byte b_t[4]", "{4'h1, 4'h2, 4'h3, 4'h4}", REJECTED),
        ("byte b_t[4]", "1.25", REJECTED),
        ("logic [31:0] b_t", "32'h12345678", ACCEPTED),
    ] {
        let source = cast_module(declaration, operand);
        let run = sources.write("cast.sv", &source).iapyx(&["cast.sv"]);
        assert_eq!(run.status, status, "{source}{}", run.stderr);
        if status == REJECTED {
            assert_eq!(run.lines().len(), 1, "{}", run.stderr);
            assert!(
                run.stderr
                    .starts_with("cast.sv:3:22: error: a value cannot be cast to"),
                "{}",
                run.stderr
            );
        } else {
            assert_eq!(run.stderr, "");
        }
    }
}

/// Grammar errors are diagnosed once at their source, even without a
/// target type or when a called constant function skips the statement.
#[test]
fn invalid_patterns_and_allocations_are_rejected_before_evaluation() {
    let sources = Sources::new("pattern-and-allocation-syntax");
    let mixed = "an assignment pattern gives a key";
    let misplaced = "`new[...]` stands only";
    let function = |statement: &str| {
        format!(
            "function automatic int f(); int a[2]; int x; int d[];\n\
                 {statement}\nreturn 1; endfunction\nlocalparam P = f();"
        )
    };
    for (body, token, message) in [
        (
            "localparam P = '{1, default: 0};".to_owned(),
            "default",
            mixed,
        ),
        (
            "localparam int A[2] = '{1, 1, default: 0};".to_owned(),
            "default",
            mixed,
        ),
        (
            "integer x; initial x = '{1, default: 0};".to_owned(),
            "default",
            mixed,
        ),
        (
            "integer x; initial x = 1 + new[3];".to_owned(),
            "new",
            misplaced,
        ),
        (
            "localparam P = '{'{1, default: 0}};".to_owned(),
            "default",
            mixed,
        ),
        (function("if (0) a = '{1, default: 0};"), "default", mixed),
        (function("if (0) x = 1 + new[3];"), "new", misplaced),
        (function("d = (new[3]);"), "new", misplaced),
    ] {
        let source = format!("module top;\n{body}\nendmodule\n");
        sources.write("top.sv", &source);
        let run = sources.iapyx(&["top.sv"]);
        assert_eq!(run.status, REJECTED, "{source}\n{}", run.stderr);
        let (line_number, line) = source
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains(token))
            .unwrap();
        let line_number = line_number + 1;
        let column = line.find(token).unwrap() + 1;
        assert_eq!(run.lines().len(), 1, "{source}\n{}", run.stderr);
        assert!(
            run.stderr
                .starts_with(&format!("top.sv:{line_number}:{column}: error: {message}")),
            "{}",
            run.stderr
        );
    }
}

/// The rule of the unsupported status: one unread construct is enough,
/// whatever other errors come with it. A clocking block statement (IEEE
/// 1800 clause 14) names a block the design holds, so the design is legal,
/// and elaboration reads the block but not the statement.
#[test]
fn an_unread_construct_is_unsupported_whatever_error_follows_from_it() {
    let sources = Sources::new("unsupported-then-error");
    sources.write(
        "top.sv",
        "module top;\n  bit clk;\n  bit d;\n  clocking cb @(posedge clk);\n    input d;\n  endclocking\n  initial begin\n    clocking cb; $display(\"tick\"); endclocking\n    $display(x);\n  end\nendmodule\n",
    );
    let run = sources.iapyx(&["top.sv"]);
    assert_eq!(run.status, UNSUPPORTED, "{}", run.stderr);
    let lines = run.lines();
    assert_eq!(lines.len(), 2, "{}", run.stderr);
    assert!(lines[0].starts_with("top.sv:8:5: error: "), "{}", lines[0]);
    assert!(lines[0].ends_with(" [sv_statements]"), "{}", lines[0]);
    assert_eq!(lines[1], "top.sv:9:14: error: nothing declares `x`");
}

/// A method that writes through the iterator of an array reduction is read
/// in a constant function, where the statement runs and where it does not
/// (IEEE 1800-2017 §7.12). An `index` of the iterator in a dimension after
/// the first, and a key iterator given an `index`, break a rule of the
/// language (§7.12.4): each is a rejected design with one error at the
/// argument, in a parameter initializer and in either statement, and not a
/// construct iapyx does not read yet.
#[test]
fn a_write_through_an_iterator_is_accepted_and_a_later_index_is_rejected() {
    let sources = Sources::new("iterator-writes");
    sources.write(
        "accepted.sv",
        "module top;\n  function automatic int f();\n    int q[2][$] = '{'{1, 2}, '{3, 4}};\n    int ks[2] = '{5, 7};\n    int a[int] = '{3: 30, 6: 60, 9: 90};\n    if (0) return q.sum with (item.pop_back()) + ks.sum with (a.last(item));\n    return q.sum with (item.pop_front()) + ks.sum with (a.next(item) * 100 + item);\n  endfunction\n  localparam int P = f();\n  if (P != 219) begin : differs\n    no_such_module u();\n  end\nendmodule\n",
    );
    let run = sources.iapyx(&["accepted.sv"]);
    assert_eq!((run.status, run.stderr.as_str()), (ACCEPTED, ""));
    assert_eq!(run.stdout, "");

    const LATER: &str = "error: the `index` of an iterator gives the index of its element in \
                         the first dimension, the one the iterator steps through, and not in \
                         dimension 2: the iterator of a `with` clause on the element gives that \
                         one (IEEE 1800-2017 §7.12.4)\n";
    const VALUE: &str = "shall be a variable of the function, which takes the key the method \
                         finds, and the `index` of an iterator is a value\n";
    let in_function = |statement: &str| {
        format!(
            "module top;\n  function automatic int f();\n    int A[2][2] = '{{'{{1, 2}}, '{{3, 4}}}};\n    int ks[2] = '{{5, 7}};\n    int a[int] = '{{3: 30, 9: 90}};\n    {statement}\n  endfunction\n  localparam int P = f();\nendmodule\n"
        )
    };
    for (name, text, reported) in [
        (
            "initializer.sv",
            "module top;\n  localparam int A[2][2] = '{'{1, 2}, '{3, 4}};\n  localparam P = A.sum(v) with (v.index(2));\nendmodule\n".to_owned(),
            format!("initializer.sv:3:41: {LATER}"),
        ),
        (
            "taken.sv",
            in_function("return A.sum(v) with (v.index(2));"),
            format!("taken.sv:6:35: {LATER}"),
        ),
        (
            "untaken.sv",
            in_function("if (0) return A.sum(v) with (v.index(2)); return 55;"),
            format!("untaken.sv:6:42: {LATER}"),
        ),
        (
            "key_taken.sv",
            in_function("return ks.sum with (a.first(item.index));"),
            format!("key_taken.sv:6:33: error: the argument of `first` {VALUE}"),
        ),
        (
            "key_untaken.sv",
            in_function("if (0) return ks.sum with (a.prev(item.index)); return 55;"),
            format!("key_untaken.sv:6:39: error: the argument of `prev` {VALUE}"),
        ),
    ] {
        sources.write(name, &text);
        let run = sources.iapyx(&[name]);
        assert_eq!(
            (run.status, run.stderr.as_str()),
            (REJECTED, reported.as_str()),
            "{name}"
        );
        assert_eq!(run.stdout, "", "{name}");
    }
}

/// A `case` generate construct whose selector or one of its items no
/// comparison reads breaks a rule of the language (IEEE 1800-2017 §12.5): it
/// is a rejected design, not a construct iapyx does not read yet, and the
/// report names the rule in the words the same `case` of a constant function
/// is reported in.
#[test]
fn a_generate_case_no_comparison_reads_is_rejected_and_not_unsupported() {
    let sources = Sources::new("generate-case");
    for (name, declarations, selector, items, reported) in [
        (
            "string_real.sv",
            "localparam string S = \"AB\";",
            "S",
            ["\"AB\"", "1.5"],
            "string_real.sv:5:5: error: an arm of a `case` beside a string shall be a string or an integral value, and this is a real\n",
        ),
        (
            "array.sv",
            "localparam int L[2] = '{1, 2};",
            "L",
            ["1", "2"],
            "array.sv:3:9: error: the selector of a `case` shall be integral, a real or a string, and this is a int $ [0:1]\n",
        ),
        (
            "void.sv",
            "function automatic void v(); endfunction",
            "v()",
            ["1", "2"],
            "void.sv:3:9: error: the selector of a `case` shall be integral, a real or a string, and this is a void\n",
        ),
        (
            "type.sv",
            "parameter type T = int;",
            "T",
            ["1", "2"],
            "type.sv:3:9: error: `int` is a type, not a value\n",
        ),
    ] {
        sources.write(
            name,
            &format!(
                "module top;\n  {declarations}\n  case ({selector})\n    {}: begin : hit initial $display(\"hit\"); end\n    {}: begin : miss initial $display(\"miss\"); end\n  endcase\nendmodule\n",
                items[0], items[1]
            ),
        );
        let run = sources.iapyx(&[name]);
        assert_eq!(
            (run.status, run.stderr.as_str()),
            (REJECTED, reported),
            "{name}"
        );
        assert_eq!(run.stdout, "", "{name}");
    }
}

#[test]
fn an_include_directory_and_a_define_reach_the_preprocessor() {
    let sources = Sources::new("options");
    sources.write("lib/names.vh", "`define REG r\n").write(
        "top.sv",
        "`include \"names.vh\"\nmodule top;\n  reg `REG;\n`ifdef TARGET\n  initial `TARGET = 1'b0;\n`else\n  initial undeclared = 1'b0;\n`endif\nendmodule\n",
    );
    for arguments in [
        ["-I", "lib", "-D", "TARGET=r"].as_slice(),
        &["-Ilib", "-DTARGET=r"],
        &["--include", "lib", "--define", "TARGET=r"],
    ] {
        let run = sources.iapyx(&[arguments, &["top.sv"]].concat());
        assert_eq!(
            (run.status, run.stderr.as_str()),
            (ACCEPTED, ""),
            "{arguments:?}"
        );
    }

    let no_directory = sources.iapyx(&["-DTARGET=r", "top.sv"]);
    assert_eq!(no_directory.status, REJECTED, "{}", no_directory.stderr);
    assert!(
        no_directory.stderr.contains("names.vh"),
        "{}",
        no_directory.stderr
    );

    let no_define = sources.iapyx(&["-Ilib", "top.sv"]);
    assert_eq!(no_define.status, REJECTED, "{}", no_define.stderr);
    assert_eq!(
        no_define.stderr,
        "top.sv:7:11: error: nothing declares `undeclared`\n"
    );

    // The value of the define arrives too, not its name alone, and the
    // diagnostic about it names the use of the macro in the file.
    let another_value = sources.iapyx(&["-Ilib", "-DTARGET=q", "top.sv"]);
    assert_eq!(another_value.status, REJECTED, "{}", another_value.stderr);
    let lines = another_value.lines();
    assert!(
        lines[0].ends_with(": error: nothing declares `q`"),
        "{}",
        another_value.stderr
    );
    assert_eq!(
        lines[1],
        "top.sv:5:11: note: in this expansion of macro `TARGET`"
    );
}

#[test]
fn several_files_are_read_as_one_design() {
    let sources = Sources::new("files");
    sources
        .write(
            "top.sv",
            "module top;\n  wire a;\n  leaf u(a);\nendmodule\n",
        )
        .write("leaf.sv", "module leaf(input wire a);\nendmodule\n");
    let both = sources.iapyx(&["top.sv", "leaf.sv"]);
    assert_eq!((both.status, both.stderr.as_str()), (ACCEPTED, ""));
    let top_alone = sources.iapyx(&["top.sv"]);
    assert_eq!(top_alone.status, REJECTED, "{}", top_alone.stderr);
    assert!(
        top_alone.stderr.starts_with("top.sv:3:3: error: "),
        "{}",
        top_alone.stderr
    );
}

#[test]
fn a_file_that_cannot_be_read_is_rejected() {
    let sources = Sources::new("unreadable");
    let run = sources.iapyx(&["missing.sv"]);
    assert_eq!(run.status, REJECTED, "{}", run.stderr);
    assert!(
        run.stderr.starts_with("missing.sv: error: "),
        "{}",
        run.stderr
    );
}

#[test]
fn a_named_top_module_is_where_elaboration_starts() {
    let sources = Sources::new("top");
    sources.write(
        "design.sv",
        "module a;\n  initial x = 1;\nendmodule\nmodule b;\nendmodule\n",
    );
    // With no top named, every module nothing instantiates is one.
    let every_root = sources.iapyx(&["design.sv"]);
    assert_eq!(every_root.status, REJECTED, "{}", every_root.stderr);
    assert_eq!(
        every_root.stderr,
        "design.sv:2:11: error: nothing declares `x`\n"
    );

    let named = sources.iapyx(&["--top", "b", "design.sv"]);
    assert_eq!((named.status, named.stderr.as_str()), (ACCEPTED, ""));

    let absent = sources.iapyx(&["--top", "c", "design.sv"]);
    assert_eq!(absent.status, REJECTED, "{}", absent.stderr);
    assert!(absent.stderr.contains("`c`"), "{}", absent.stderr);
}

#[test]
fn verilog_reads_a_word_ieee_1800_reserves_as_a_name() {
    let sources = Sources::new("verilog");
    sources.write("top.v", "module top;\n  wire logic;\nendmodule\n");
    let systemverilog = sources.iapyx(&["top.v"]);
    assert_eq!(systemverilog.status, REJECTED, "{}", systemverilog.stderr);
    assert!(
        systemverilog.stderr.starts_with("top.v:2:"),
        "{}",
        systemverilog.stderr
    );
    let verilog = sources.iapyx(&["--verilog", "top.v"]);
    assert_eq!((verilog.status, verilog.stderr.as_str()), (ACCEPTED, ""));
}

#[test]
fn a_run_stopped_after_parsing_does_not_elaborate() {
    let sources = Sources::new("parsing");
    sources
        .write("undeclared.sv", UNDECLARED)
        .write("covergroup.sv", COVERGROUP);
    for file in ["undeclared.sv", "covergroup.sv"] {
        let run = sources.iapyx(&["--stop-after", "parsing", file]);
        assert_eq!(
            (run.status, run.stdout.as_str(), run.stderr.as_str()),
            (ACCEPTED, "", ""),
            "{file}"
        );
    }
    // Elaboration is the stage a run stops after when none is named.
    for (file, status) in [("undeclared.sv", REJECTED), ("covergroup.sv", UNSUPPORTED)] {
        let named = sources.iapyx(&["--stop-after", "elaboration", file]);
        let default = sources.iapyx(&[file]);
        assert_eq!(named.status, status, "{file}: {}", named.stderr);
        assert_eq!(
            (default.status, &default.stderr),
            (named.status, &named.stderr)
        );
    }
}

#[test]
fn a_bad_default_nettype_is_reported_once_and_keeps_the_previous_default() {
    let sources = Sources::new("default-nettype");
    sources
        .write(
            "top.sv",
            "`default_nettype none\n`include \"bad.svh\"\nmodule top; assign x = 1; endmodule\n",
        )
        .write(
            "bad.svh",
            "  `default_nettype bogus\n`default_nettype // missing\n`default_nettype supply0\n",
        );
    let parsed = sources.iapyx(&["--stop-after", "parsing", "top.sv"]);
    assert_eq!(parsed.status, REJECTED);
    let errors = parsed.lines();
    assert_eq!(errors.len(), 3, "{}", parsed.stderr);
    for (line, at) in errors.iter().zip(["1:3", "2:1", "3:1"]) {
        assert!(
            line.contains(&format!("bad.svh:{at}: error: malformed `default_nettype`")),
            "{line}"
        );
    }
    let elaborated = sources.iapyx(&["top.sv"]);
    assert_eq!(elaborated.status, REJECTED);
    let lines = elaborated.lines();
    assert_eq!(lines.len(), 4, "{}", elaborated.stderr);
    assert_eq!(lines[..3], errors);
    assert_eq!(
        lines[3],
        "top.sv:3:20: error: `x` is not declared, and `default_nettype none` forbids an implicit net"
    );
}

/// `default_nettype` can be used only outside of design elements (IEEE
/// 1800-2017 §22.8). The command reports one inside a module once, where
/// it is written: in the file included there, or in the macro that holds
/// it. The default before the module stays in effect.
#[test]
fn a_default_nettype_inside_a_module_is_reported_where_it_is_written() {
    let sources = Sources::new("default-nettype-placement");
    sources
        .write(
            "top.sv",
            concat!(
                "`default_nettype none\n",
                "module top;\n",
                "`include \"strict.svh\"\n",
                "  assign x = 1;\n",
                "endmodule\n",
            ),
        )
        .write(
            "strict.svh",
            "// every net is declared\n`default_nettype wire\n",
        )
        .write(
            "macro.sv",
            concat!(
                "`define LOOSE `default_nettype wire\n",
                "module top;\n",
                "  `LOOSE\n",
                "  assign x = 1;\n",
                "endmodule\n",
            ),
        )
        .write(
            "outside.sv",
            "`include \"strict.svh\"\nmodule top; assign x = 1; endmodule `default_nettype none\n",
        );
    let run = sources.iapyx(&["top.sv"]);
    assert_eq!(run.status, REJECTED);
    assert_eq!(
        run.lines(),
        [
            "strict.svh:2:1: error: `default_nettype` is not allowed inside the module `top`",
            "top.sv:4:10: error: `x` is not declared, and `default_nettype none` forbids an implicit net",
        ],
        "{}",
        run.stderr
    );
    for args in [&["macro.sv"][..], &["--verilog", "macro.sv"]] {
        let run = sources.iapyx(args);
        assert_eq!(run.status, REJECTED);
        assert_eq!(
            run.lines()[0],
            "macro.sv:1:15: error: `default_nettype` is not allowed inside the module `top`",
            "{}",
            run.stderr
        );
        assert_eq!(run.lines().len(), 3, "{}", run.stderr);
    }
    let run = sources.iapyx(&["outside.sv"]);
    assert_eq!(run.status, ACCEPTED, "{}", run.stderr);
    assert!(run.lines().is_empty(), "{}", run.stderr);
}

#[test]
fn a_misplaced_resetall_is_reported_once_and_keeps_none_in_effect() {
    let sources = Sources::new("resetall-placement");
    sources
        .write(
            "top.sv",
            concat!(
                "`default_nettype none\n",
                "module top;\n",
                "`include \"reset.svh\"\n",
                "  assign x = 1;\n",
                "endmodule\n",
                "`include \"reset.svh\"\n",
                "module later; assign y = 1; endmodule\n",
            ),
        )
        .write("reset.svh", "  `resetall\n");
    for args in [&["top.sv"][..], &["--verilog", "top.sv"]] {
        let run = sources.iapyx(args);
        assert_eq!(run.status, REJECTED, "{}", run.stderr);
        assert_eq!(
            run.lines(),
            [
                "reset.svh:1:3: error: `resetall` is not allowed inside the module `top`",
                "top.sv:4:10: error: `x` is not declared, and `default_nettype none` forbids an implicit net",
            ],
            "{}",
            run.stderr
        );
    }
    let parsed = sources.iapyx(&["--stop-after", "parsing", "top.sv"]);
    assert_eq!(parsed.status, REJECTED);
    assert_eq!(
        parsed.lines(),
        ["reset.svh:1:3: error: `resetall` is not allowed inside a design element"]
    );
}

#[test]
fn a_resetall_in_an_unterminated_module_is_reported_with_the_missing_keyword() {
    let sources = Sources::new("resetall-unterminated");
    sources.write(
        "missing.v",
        concat!(
            "`default_nettype none\n",
            "`timescale 10ns/1ps\n",
            "module m;\n",
            "  `resetall\n",
            "primitive inv(o, i); output o; input i;\n",
            "  table 0 : 1; 1 : 0; endtable\n",
            "endprimitive\n",
            "module top; assign x = 1; endmodule\n",
        ),
    );
    let run = sources.iapyx(&["--verilog", "missing.v"]);
    assert_eq!(run.status, REJECTED);
    let mut lines = run.lines();
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            "missing.v:4:3: error: `resetall` is not allowed inside the module `m`",
            "missing.v:5:1: error: expected `endmodule`, found `primitive`",
            "missing.v:8:20: error: `x` is not declared, and `default_nettype none` forbids an implicit net",
        ],
        "{}",
        run.stderr
    );
}

#[test]
fn resetall_placement_uses_the_declarations_in_each_expansion() {
    let sources = Sources::new("resetall-macro");
    sources.write(
        "top.sv",
        concat!(
            "`define CLEAR `resetall\n",
            "`default_nettype none\n",
            "module top; endmodule\n",
            "`CLEAR\n",
            ": top\n",
            "`CLEAR\n",
            "module later; assign x = 1; endmodule\n",
        ),
    );
    let run = sources.iapyx(&["top.sv"]);
    assert_eq!(run.status, REJECTED);
    assert_eq!(
        run.lines(),
        [
            "top.sv:1:15: error: `resetall` is not allowed inside the module `top`",
            "top.sv:4:1: note: in this expansion of macro `CLEAR`",
            "top.sv:1:9: note: macro `CLEAR` defined here",
        ]
    );
}

/// A keyword count would mistake this Verilog net for a second element.
#[test]
fn a_net_named_interface_does_not_block_a_verilog_resetall() {
    let sources = Sources::new("resetall-verilog");
    sources.write(
        "top.v",
        concat!(
            "`default_nettype none\n",
            "module a; wire interface; endmodule\n",
            "`resetall\n",
            "module top; assign x = 1; endmodule\n",
        ),
    );
    let run = sources.iapyx(&["--verilog", "top.v"]);
    assert_eq!((run.status, run.stderr.as_str()), (ACCEPTED, ""));
}

#[test]
fn default_nettype_errors_in_separate_expansions_are_distinct() {
    let sources = Sources::new("default-nettype-expansions");
    // Preprocessing sees a valid `wire` in the second expansion. Only
    // elaboration sees the whole operand after the following text joins it.
    sources.write(
        "top.sv",
        concat!(
            "`define NET(t) `default_nettype t\n",
            "`default_nettype none\n",
            "`NET(bogus)\n",
            "`NET(wire)bad\n",
            "module top; assign x = 1; endmodule\n",
        ),
    );
    for args in [&["top.sv"][..], &["--verilog", "top.sv"]] {
        let run = sources.iapyx(args);
        assert_eq!(run.status, REJECTED);
        let lines = run.lines();
        assert_eq!(lines.len(), 7, "{}", run.stderr);
        assert!(lines[0].starts_with("top.sv:1:16: error: malformed `default_nettype`"));
        assert!(lines[0].contains("`bogus`"));
        assert_eq!(
            lines[1..],
            [
                "top.sv:3:1: note: in this expansion of macro `NET'",
                "top.sv:1:9: note: macro `NET' defined here",
                "top.sv:1:16: error: `default_nettype wirebad` names no net type",
                "top.sv:4:1: note: in this expansion of macro `NET`",
                "top.sv:1:9: note: macro `NET` defined here",
                "top.sv:5:20: error: `x` is not declared, and `default_nettype none` forbids an implicit net",
            ]
        );
    }
}

#[test]
fn a_bad_default_nettype_after_other_macro_text_is_reported_once() {
    let sources = Sources::new("default-nettype-macro-text");
    sources.write(
        "top.sv",
        concat!(
            "`define BAD module a; endmodule `default_nettype supply0\n",
            "`BAD\n",
            "module top; assign x = 1; endmodule\n",
        ),
    );
    for args in [&["top.sv"][..], &["--verilog", "top.sv"]] {
        let run = sources.iapyx(args);
        assert_eq!(run.status, REJECTED);
        let lines = run.lines();
        assert_eq!(lines.len(), 3, "{}", run.stderr);
        assert!(lines[0].contains("error: malformed `default_nettype` directive: `supply0`"));
        assert_eq!(
            lines[1..],
            [
                "top.sv:2:1: note: in this expansion of macro `BAD'",
                "top.sv:1:9: note: macro `BAD' defined here",
            ]
        );
    }
}

#[test]
fn a_run_stopped_after_parsing_rejects_what_does_not_preprocess_or_parse() {
    let sources = Sources::new("parsing-errors");
    sources
        .write("syntax.sv", "module top;\n  wire w\nendmodule\n")
        .write("includes.sv", "`include \"body.vh\"\n")
        .write("body.vh", "module top;\n  wire w\nendmodule\n")
        .write("macro.sv", "module top;\n  wire `NOTHING;\nendmodule\n");

    let syntax = sources.iapyx(&["--stop-after", "parsing", "syntax.sv"]);
    assert_eq!(syntax.status, REJECTED, "{}", syntax.stderr);
    let lines = syntax.lines();
    assert_eq!(lines.len(), 1, "{}", syntax.stderr);
    assert!(
        lines[0].starts_with("syntax.sv:3:1: error: "),
        "{}",
        lines[0]
    );
    assert_eq!(syntax.stdout, "");
    // Elaboration passes the parser's diagnostic on at the same place.
    let elaborated = sources.iapyx(&["syntax.sv"]);
    assert_eq!(elaborated.status, REJECTED, "{}", elaborated.stderr);
    assert!(
        elaborated.stderr.starts_with(lines[0]),
        "{}",
        elaborated.stderr
    );

    // A position in an included file is that file's, not the unit's.
    let included = sources.iapyx(&["--stop-after", "parsing", "includes.sv"]);
    assert_eq!(included.status, REJECTED, "{}", included.stderr);
    assert!(
        included.stderr.contains("body.vh:3:1: error: "),
        "{}",
        included.stderr
    );

    let macro_use = sources.iapyx(&["--stop-after", "parsing", "macro.sv"]);
    assert_eq!(macro_use.status, REJECTED, "{}", macro_use.stderr);
    assert!(
        macro_use.stderr.starts_with("macro.sv:2:8: error: "),
        "{}",
        macro_use.stderr
    );
}

#[test]
fn a_run_asked_to_simulate_is_refused_before_it_reads_a_file() {
    let sources = Sources::new("simulation");
    sources.write("top.sv", EMPTY_MODULE);
    for file in ["top.sv", "missing.sv"] {
        let run = sources.iapyx(&["--stop-after", "simulation", file]);
        assert_eq!(run.status, UNSUPPORTED, "{}", run.stderr);
        assert_eq!(
            run.stderr,
            "iapyx: the simulation kernel is not built yet; a run stops after parsing or elaboration\n"
        );
        assert_eq!(run.stdout, "");
    }
}

#[test]
fn a_command_line_it_cannot_read_is_a_usage_error() {
    let sources = Sources::new("usage");
    sources.write("top.sv", EMPTY_MODULE);
    for (arguments, message) in [
        (&[][..], "no file to read"),
        (&["--stop-after", "parsing"], "no file to read"),
        (&["--bogus", "top.sv"], "unknown option --bogus"),
        (
            &["--stop-after", "linking", "top.sv"],
            "unknown stage linking",
        ),
        (&["top.sv", "--stop-after"], "--stop-after needs a value"),
        (&["top.sv", "--top"], "--top needs a value"),
        (&["top.sv", "-I"], "-I needs a value"),
        (&["top.sv", "-D"], "-D needs a value"),
        (
            &["--top", "top", "--top", "other", "top.sv"],
            "--top is given twice",
        ),
    ] {
        let run = sources.iapyx(arguments);
        assert_eq!(run.status, USAGE, "{arguments:?}: {}", run.stderr);
        assert!(
            run.stderr.starts_with(&format!("iapyx: {message}\n")),
            "{arguments:?}: {}",
            run.stderr
        );
        assert!(run.stderr.contains("usage: iapyx"), "{arguments:?}");
        assert_eq!(run.stdout, "", "{arguments:?}");
    }
}

#[test]
fn help_prints_the_usage_with_every_exit_status() {
    let sources = Sources::new("help");
    for flag in ["-h", "--help"] {
        let run = sources.iapyx(&[flag]);
        assert_eq!((run.status, run.stderr.as_str()), (ACCEPTED, ""));
        assert!(run.stdout.contains("usage: iapyx"), "{}", run.stdout);
        for option in [
            "--include",
            "--define",
            "--top",
            "--verilog",
            "--stop-after",
        ] {
            assert!(run.stdout.contains(option), "{option}: {}", run.stdout);
        }
        for status in [ACCEPTED, REJECTED, USAGE, UNSUPPORTED] {
            assert!(
                run.stdout.contains(&format!(" {status} ")),
                "{status}: {}",
                run.stdout
            );
        }
    }
}
