//! What the preprocessor does with each directive, and where it says every
//! byte of the result came from.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use iapyx_preproc::diagnostic::Severity;
use iapyx_preproc::{preprocess, preprocess_with, Loader, Options, Preprocessed};

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

use oracle_scratch::Scratch;

/// Sources held in memory, so a test needs no files on disk.
#[derive(Default)]
struct Memory(BTreeMap<String, String>);

impl Memory {
    fn new(sources: &[(&str, &str)]) -> Self {
        Memory(
            sources
                .iter()
                .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
                .collect(),
        )
    }

    fn run(&self, options: Options, files: &[&str]) -> Preprocessed {
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        preprocess_with(self, &files, &options)
    }

    fn one(&self, text: &str) -> Preprocessed {
        Memory::new(&[("top.v", text)]).run(Options::default(), &["top.v"])
    }

    fn errors(&self, text: &str) -> Vec<String> {
        self.one(text)
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(ToString::to_string)
            .collect()
    }
}

impl Loader for Memory {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0
            .get(path.to_string_lossy().as_ref())
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
    }

    fn exists(&self, path: &Path) -> bool {
        self.0.contains_key(path.to_string_lossy().as_ref())
    }
}

/// The output with the blank lines a directive leaves removed, to compare
/// with what a reader expects to see.
fn squeezed(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Sources in memory where the listed files are found but cannot be read, as
/// one without permission to read it cannot.
struct Locked<'a> {
    readable: Memory,
    unreadable: &'a [&'a str],
}

impl Loader for Locked<'_> {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        if self.unreadable.contains(&path.to_string_lossy().as_ref()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "permission denied",
            ));
        }
        self.readable.load(path)
    }

    fn exists(&self, path: &Path) -> bool {
        self.unreadable.contains(&path.to_string_lossy().as_ref()) || self.readable.exists(path)
    }
}

fn run(loader: &dyn Loader, options: Options, files: &[&str]) -> Preprocessed {
    let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
    preprocess_with(loader, &files, &options)
}

fn sources(sources: &[(&str, &str)], options: Options, files: &[&str]) -> Preprocessed {
    Memory::new(sources).run(options, files)
}

#[test]
fn macros_expand_with_arguments_and_defaults() {
    let out = sources(
        &[(
            "top.v",
            concat!(
                "`define FOUR 5\n",
                "`define GREET(name, punct = \"!\") $display(\"hi\", name, punct);\n",
                "`define TWICE(x) x x\n",
                "module m;\n",
                "`GREET(ann)\n",
                "`GREET(ann, \"?\")\n",
                "wire [`TWICE(7):0] w;\n",
                "endmodule\n",
            ),
        )],
        Options::default(),
        &["top.v"],
    );
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(
        squeezed(&out.text),
        "module m;\n$display(\"hi\", ann, \"!\");\n$display(\"hi\", ann, \"?\");\nwire [7 7:0] w;\nendmodule"
    );
    assert_eq!(out.macros, ["FOUR", "GREET", "TWICE"]);
}

#[test]
fn an_omitted_or_empty_actual_argument_takes_its_default() {
    let text = concat!(
        "`define M(a = 5, b = \"B\", c = \"C\") [a][b][c]\n",
        "wire `M(, 2, 3) x;\n",
        "wire `M(1, , 3) y;\n",
        "wire `M(1, 2) z;\n",
        "wire `M(1) q;\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(
        squeezed(&out.text),
        "wire [5][2][3] x;\nwire [1][\"B\"][3] y;\nwire [1][2][\"C\"] z;\nwire [1][\"B\"][\"C\"] q;"
    );
    let missing = Memory::default().one("`define N(a = 5, b) [a][b]\nwire `N(1) w;\n");
    assert!(missing.has_errors());
    assert!(missing
        .diagnostics
        .iter()
        .any(|d| d.message.contains("too few arguments")));
    assert_eq!(squeezed(&missing.text), "wire  w;");
}

#[test]
fn an_argument_count_that_does_not_match_is_an_error() {
    let memory = Memory::default();
    assert!(memory
        .errors("`define D(x,y) x\n`D(1)\n")
        .iter()
        .any(|e| e.contains("too few arguments")));
    assert!(memory
        .errors("`define D(x,y) x\n`D(1,2,3)\n")
        .iter()
        .any(|e| e.contains("takes 2 arguments, not 3")));
    assert!(memory
        .errors("`define D(x = 1) x\n`D\n")
        .iter()
        .any(|e| e.contains("must be followed by")));
    assert!(memory
        .errors("`NOPE\n")
        .iter()
        .any(|e| e.contains("`NOPE` is not defined")));
}

#[test]
fn macro_strings_pasting_and_nesting() {
    let text = concat!(
        "`define msg(x,y) `\"x: `\\`\"y`\\`\"`\"\n",
        "`define append(f) f``_master\n",
        "`define ONE 1\n",
        "`define CAT(a,b) a``b\n",
        "`define STR(x) `\"x`\"\n",
        "`define LO `\"`ONE, world`\"\n",
        "`define SELF SELF\n",
        "module m;\n",
        "initial $display(`msg(left side,right side), `append(clock), `CAT(`ONE,2), `STR(`ONE));\n",
        "initial $display(`LO, `SELF, \"`ONE inside a string\");\n",
        "endmodule\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(
        squeezed(&out.text),
        concat!(
            "module m;\n",
            "initial $display(\"left side: \\\"right side\\\"\", clock_master, 12, \"1\");\n",
            "initial $display(\"1, world\", SELF, \"`ONE inside a string\");\n",
            "endmodule"
        )
    );
}

#[test]
fn a_formal_argument_is_substituted_only_as_a_whole_word() {
    let text = concat!(
        "`define H(x) \"Hello, x\" + xx + x1 + x\n",
        "wire `H(world);\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert_eq!(squeezed(&out.text), "wire \"Hello, x\" + xx + x1 + world;");
}

#[test]
fn a_use_that_spans_lines_keeps_the_line_numbers_that_follow() {
    let text = "`define D(a,b) [a][b]\nwire `D(1,\n2) x; // line 3\nwire y; // line 4\n";
    let out = Memory::new(&[("top.v", text)]).one(text);
    let lines: Vec<&str> = out.text.lines().collect();
    assert_eq!(lines.len(), 4, "{:?}", lines);
    assert!(lines[2].contains("[1][2] x;"), "{:?}", lines);
    assert!(lines[3].contains("wire y; // line 4"), "{:?}", lines);
}

#[test]
fn line_comments_are_dropped_from_macro_text_and_block_comments_become_spaces() {
    let text = concat!(
        "`define A 1 // not part of the text\n",
        "`define B 2 /* a\n   block\n   comment */ 3\n",
        "wire `A, `B;\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    let lines: Vec<&str> = out.text.lines().collect();
    assert_eq!(lines.len(), 5);
    assert!(lines[4].contains("wire 1, 2   3;"), "{:?}", lines[4]);
}

#[test]
fn a_macro_defined_with_a_directive_name_or_a_split_string_is_rejected() {
    let memory = Memory::default();
    assert!(memory
        .errors("`define define \"illegal\"\n")
        .iter()
        .any(|e| e.contains("compiler directive")));
    assert!(memory
        .errors("`define first_half \"start of string\nwire w;\n")
        .iter()
        .any(|e| e.contains("same line")));
}

#[test]
fn macros_may_expand_to_directives_and_undefineall_clears_them() {
    let text = concat!(
        "`define DO_IT `define INNER 42\n",
        "`define DO_INC `include \"inc.vh\"\n",
        "module m;\n",
        "`DO_IT\n",
        "`DO_INC\n",
        "initial $display(`INNER, `FROM_INC);\n",
        "`undef INNER\n",
        "`undefineall\n",
        "initial $display(`INNER);\n",
        "endmodule\n",
    );
    let out = sources(
        &[("top.v", text), ("inc.vh", "`define FROM_INC 7\n")],
        Options::default(),
        &["top.v"],
    );
    assert_eq!(
        squeezed(&out.text),
        "module m;\ninitial $display(42, 7);\ninitial $display();\nendmodule"
    );
    assert_eq!(out.macros, Vec::<String>::new());
    assert!(out
        .diagnostics
        .iter()
        .any(|d| d.message.contains("`INNER` is not defined")));
}

#[test]
fn conditionals_keep_one_branch_and_track_nesting_through_skipped_text() {
    let text = concat!(
        "`define FEATURE\n",
        "module m;\n",
        "`ifdef MISSING\n",
        "/* a comment with `else inside */\n",
        "wire dropped;\n",
        "`elsif FEATURE\n",
        "wire kept1;\n",
        "`else\n",
        "wire dropped2;\n",
        "`endif\n",
        "`ifndef FEATURE\n",
        "wire s = \"`else\";\n",
        "wire dropped3;\n",
        "`else\n",
        "wire kept2;\n",
        "`endif\n",
        "wire a `ifdef FEATURE , b `endif ;\n",
        "`ifdef A\n",
        "`ifdef B\n",
        "wire deep;\n",
        "`endif\n",
        "wire dropped4;\n",
        "`endif\n",
        "endmodule\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    let lines: Vec<&str> = out.text.lines().collect();
    let kept: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("wire") || line.contains(", b"))
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(kept, [7, 15, 17]);
    assert!(lines[6].trim().starts_with("wire kept1;"), "{:?}", lines[6]);
    assert!(
        lines[16].starts_with("wire a  , b") && lines[16].ends_with(";"),
        "{:?}",
        lines[16]
    );
}

#[test]
fn an_unterminated_ifdef_warns_and_a_stray_endif_is_an_error() {
    let memory = Memory::default();
    let out = memory.one("`ifdef A\nwire w;\n");
    assert!(!out.has_errors());
    assert!(out
        .diagnostics
        .iter()
        .any(|d| d.message.contains("no `endif`")));
    assert_eq!(out.text, "\n\n");
    assert!(memory
        .errors("`endif\n")
        .iter()
        .any(|e| e.contains("without a matching")));
    assert!(memory
        .errors("`ifdef A\n`else\n`else\n`endif\n")
        .iter()
        .any(|e| e.contains("after `else`")));
}

#[test]
fn elsif_tests_only_the_name_and_maps_the_rest_of_the_line_as_source() {
    let out = Memory::default().one(concat!(
        "`define W 0\n",
        "`ifdef MISSING\n",
        "`elsif OTHER wire dropped;\n",
        "`elsif W > 4\n",
        "`elsif W wire dropped;\n",
        "`else wire dropped;\n",
        "`endif\n",
    ));
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(squeezed(&out.text), "> 4");
    let operator = out.text.find('>').unwrap();
    assert_eq!(
        out.map.position(operator).unwrap().to_string(),
        "top.v:4:10"
    );
}

#[test]
fn elsif_needs_a_macro_name() {
    let memory = Memory::default();
    for condition in [
        "",
        "1 +",
        "(1",
        "1 + 1 == 2",
        "\"A\" == \"A\"",
        "!B",
        "(B && C)",
        "`W",
        "/* a\nb */ B",
    ] {
        assert_eq!(
            memory.errors(&format!("`ifdef A\n`elsif {condition}\n`endif\n")),
            ["top.v:2:1: error: `elsif` needs a macro name"],
            "{condition}"
        );
        // The same after an earlier branch was taken, and nothing of the
        // later branch is kept.
        let out = memory.one(&format!(
            "`define A\n`ifdef A\n`elsif {condition}\nwire skipped;\n`endif\n"
        ));
        let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
        assert_eq!(
            rendered,
            ["top.v:3:1: error: `elsif` needs a macro name"],
            "{condition}"
        );
        assert_eq!(out.text.trim(), "", "{condition}");
    }
}

#[test]
fn a_selected_branch_stays_apart_from_the_token_before_its_group() {
    for (program, expected) in [
        ("`define B\n1 &`ifdef A 0 `elsif B &2;\n`endif\n", "1 & &2;"),
        (
            "`define B\nwire`ifdef A x; `elsif B y;\n`endif\n",
            "wire y;",
        ),
        ("`define A\nwire`ifdef A x;\n`endif\n", "wire x;"),
        // An empty expansion owes no space, with or without a line break.
        ("`define E\n1 &`E&2;\n", "1 &&2;"),
        ("`define E\n1 &`E&2;", "1 &&2;"),
        ("`define F(x) x\n1 &`F()&2;\n", "1 &&2;"),
        ("`define E `ifdef NO `endif\n1 &`E&2;\n", "1 &&2;"),
        // Nor does a group with no branch selected.
        ("1 &`ifdef A `endif&2;\n", "1 &&2;"),
        // A selected branch with no text or whitespace adds none either.
        ("`define A\n1 &`ifdef A`endif&2;\n", "1 &&2;"),
        ("1 &`ifdef A 0 `else&2;\n`endif\n", "1 & &2;"),
    ] {
        let out = Memory::default().one(program);
        assert!(!out.has_errors(), "{:?}", out.diagnostics);
        let words: Vec<&str> = out.text.split_whitespace().collect();
        assert_eq!(words.join(" "), expected, "{program}");
        assert!(out.map.check().is_ok());
    }
}

#[test]
fn selected_branch_whitespace_survives_removed_directives() {
    for branch in [
        "`ifdef A 0 `elsif B `endif",
        "`ifdef A 0 `elsif B `ifdef C 0 `endif`endif",
        "`ifdef A 0 `elsif B `E`endif",
        "`ifdef A 0 `elsif B/* gap */`endif",
        "`ifdef B `elsif A 0 `endif",
    ] {
        let program = format!(
            "`define B\n`define E\nmodule top;\n  localparam P = 1 &{branch}&2;\nendmodule\n"
        );
        let out = Memory::default().one(&program);
        assert!(!out.has_errors(), "{:?}", out.diagnostics);
        assert!(
            out.text.contains("localparam P = 1 & &2;"),
            "{branch}: {:?}",
            out.text
        );
        assert!(out.map.check().is_ok());
    }
}

#[test]
fn elsif_keeps_a_continued_string_in_a_macro_use_on_its_line() {
    let program = concat!(
        "`define ID(x) x\n",
        "`ifdef MISSING\n",
        "`elsif ID `ID(`ID(\"a\\\nb\"))\n",
        "`endif\n",
    );
    for newline in ["\n", "\r\n"] {
        let out = Memory::default().one(&program.replace('\n', newline));
        assert!(!out.has_errors(), "{:?}", out.diagnostics);
        assert_eq!(out.text.trim(), format!("\"a\\{newline}b\""));
        assert!(out.map.check().is_ok());
    }
}

#[test]
fn includes_are_inlined_and_found_by_the_search_order() {
    let text = concat!(
        "`include \"sub/a.vh\"\n",
        "`include <b.vh>\n",
        "`define DIR(name) `\"name`\"\n",
        "`include `DIR(c.vh)\n",
        "`include \"sub/a.vh\" // a comment after is fine\n",
        "initial $display(`A, `B, `C);\n",
    );
    let options = Options {
        include_paths: vec![PathBuf::from("lib")],
        ..Options::default()
    };
    let out = sources(
        &[
            ("top.v", text),
            ("sub/a.vh", "`define A 1\nwire a_wire;\n"),
            ("lib/b.vh", "`define B 2\n"),
            ("c.vh", "`define C 3\n"),
        ],
        options,
        &["top.v"],
    );
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(
        squeezed(&out.text),
        "wire a_wire;\nwire a_wire;\ninitial $display(1, 2, 3);"
    );
    let missing = sources(
        &[("top.v", "`include \"nowhere.vh\"\n")],
        Options::default(),
        &["top.v"],
    );
    assert!(missing.has_errors());
    assert!(missing.diagnostics[0]
        .message
        .contains("cannot find the include file"));
}

#[test]
fn root_and_include_reads_of_the_same_path_are_cached_separately() {
    struct Views(Memory);

    impl Loader for Views {
        fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
            self.0.load(path)
        }

        fn load_include(&self, path: &Path) -> io::Result<Vec<u8>> {
            assert_eq!(path, Path::new("shared.v"));
            Ok(b"wire include_view;\n".to_vec())
        }

        fn exists(&self, path: &Path) -> bool {
            self.0.exists(path)
        }
    }

    let loader = Views(Memory::new(&[
        ("shared.v", "wire root_view;\n"),
        ("top.v", "`include \"shared.v\"\n`include \"shared.v\"\n"),
    ]));
    for (files, expected) in [
        (
            ["shared.v", "top.v", "shared.v"],
            "wire root_view;\nwire include_view;\nwire include_view;\nwire root_view;",
        ),
        (
            ["top.v", "shared.v", "shared.v"],
            "wire include_view;\nwire include_view;\nwire root_view;\nwire root_view;",
        ),
    ] {
        let out = run(&loader, Options::default(), &files);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(squeezed(&out.text), expected);
        assert!(out.map.check().is_ok());
        // Two views of shared.v and one of top.v, even with repeated reads.
        assert_eq!(out.map.sources().files().len(), 3);
    }
}

#[test]
fn an_include_file_that_cannot_be_read_is_reported_at_the_include_directive() {
    let locked = Locked {
        readable: Memory::new(&[
            ("top.v", "`include \"mid.vh\"\nmodule m;\nendmodule\n"),
            ("mid.vh", "`include \"locked.vh\"\nwire mid;\n"),
        ]),
        unreadable: &["locked.vh"],
    };
    let out = run(&locked, Options::default(), &["top.v"]);
    let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(
        rendered,
        ["mid.vh:1:1: error: cannot read locked.vh: permission denied"]
    );
    assert_eq!(out.diagnostics[0].primary.path, PathBuf::from("mid.vh"));
    assert_eq!(squeezed(&out.text), "wire mid;\nmodule m;\nendmodule");
    assert!(out.map.check().is_ok());

    let locked = Locked {
        readable: Memory::new(&[(
            "top.v",
            "`define DO_INC `include \"locked.vh\"\n`DO_INC\nmodule m;\nendmodule\n",
        )]),
        unreadable: &["locked.vh"],
    };
    let out = run(&locked, Options::default(), &["top.v"]);
    let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(
        rendered,
        [concat!(
            "top.v:1:16: error: cannot read locked.vh: permission denied\n",
            "top.v:2:1: note: in this expansion of macro `DO_INC'\n",
            "top.v:1:9: note: macro `DO_INC' defined here"
        )]
    );
    assert_eq!(squeezed(&out.text), "module m;\nendmodule");
}

/// The rendered diagnostics of one file on disk, preprocessed from the file
/// system.
fn rendered_from_disk(file: &Path, options: &Options) -> Vec<String> {
    preprocess(std::slice::from_ref(&file.to_path_buf()), options)
        .diagnostics
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// `/dev/null` is a character device, not a regular file, and it is still
/// the file the include names: it reads as the empty file, as both
/// references read it. A directory is not a file to include, by an absolute
/// path either.
#[cfg(unix)]
#[test]
fn an_include_of_dev_null_is_the_empty_file_and_a_directory_is_not_found() {
    let work = Scratch::new("iapyx-preproc", "include-dev-null");
    let top = work.path().join("top.v");
    fs::write(&top, "`include \"/dev/null\"\nmodule m;\nendmodule\n").expect("the source");
    let out = preprocess(std::slice::from_ref(&top), &Options::default());
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(squeezed(&out.text), "module m;\nendmodule");
    assert!(out.map.check().is_ok());
    let module = out.map.position(out.text.find("module").unwrap()).unwrap();
    assert_eq!((module.path, module.line, module.column), (top, 2, 1));

    let top = work.path().join("directory.v");
    fs::write(&top, "`include \"/dev\"\nmodule m;\nendmodule\n").expect("the source");
    assert_eq!(
        rendered_from_disk(&top, &Options::default()),
        [format!(
            "{}:1:1: error: cannot find the include file `/dev`",
            top.display()
        )]
    );
}

#[cfg(unix)]
#[test]
fn the_default_loader_lookup_still_skips_special_files() {
    use std::os::unix::fs::symlink;

    struct DefaultLoader;

    impl Loader for DefaultLoader {
        fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
            fs::read(path)
        }
    }

    let work = Scratch::new("iapyx-preproc", "custom-loader");
    let first = work.path().join("first");
    let second = work.path().join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    symlink("/dev/null", first.join("kind.vh")).unwrap();
    fs::write(second.join("kind.vh"), "wire from_second;\n").unwrap();
    let top = work.path().join("top.v");
    fs::write(&top, "`include \"/dev/null\"\n`include <kind.vh>\n").unwrap();
    let options = Options {
        include_paths: vec![first, second],
        ..Options::default()
    };

    let out = preprocess_with(&DefaultLoader, std::slice::from_ref(&top), &options);
    let errors: Vec<_> = out.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(
        errors,
        [format!(
            "{}:1:1: error: cannot find the include file `/dev/null`",
            top.display()
        )]
    );
    assert_eq!(squeezed(&out.text), "wire from_second;");
    assert!(out.map.check().is_ok());
}

/// A special file found on the include path gets an error at the directive.
#[cfg(unix)]
#[test]
fn an_include_rejects_a_fifo_without_waiting_for_a_writer() {
    use std::os::unix::fs::symlink;
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::Duration;

    let work = Scratch::new("iapyx-preproc", "include-special");
    let fifo = work.path().join("stream.vh");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    symlink("/dev/null", work.path().join("empty.vh")).expect("the null device alias");
    let top = work.path().join("top.v");
    fs::write(
        &top,
        "`include <empty.vh>\n`include <stream.vh>\nmodule m;\nendmodule\n",
    )
    .expect("the source");

    let options = Options {
        include_paths: vec![work.path().to_owned()],
        ..Options::default()
    };
    let (send, receive) = mpsc::channel();
    let source = top.clone();
    std::thread::spawn(move || send.send(preprocess(&[source], &options)).unwrap());
    let out = receive
        .recv_timeout(Duration::from_secs(5))
        .expect("include waited for a FIFO writer");
    let errors: Vec<_> = out.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(
        errors,
        [format!(
            "{}:2:1: error: cannot read {}: include requires a regular file or the null device",
            top.display(),
            fifo.display()
        )]
    );
    assert_eq!(squeezed(&out.text), "module m;\nendmodule");
}

/// A directory that has the name of the include is not the include: the
/// search passes over it and takes the file a later directory holds.
#[test]
fn an_include_passes_over_a_directory_of_its_name_for_the_file_after_it() {
    let work = Scratch::new("iapyx-preproc", "include-directory");
    let first = work.path().join("first");
    let second = work.path().join("second");
    fs::create_dir_all(first.join("kind.vh")).expect("the directory named as the include");
    fs::create_dir_all(&second).expect("the second include directory");
    fs::write(second.join("kind.vh"), "wire from_second;\n").expect("the included file");
    let top = work.path().join("top.v");
    fs::write(&top, "`include \"kind.vh\"\nmodule m;\nendmodule\n").expect("the source");

    let options = Options {
        include_paths: vec![first.clone(), second],
        ..Options::default()
    };
    let out = preprocess(std::slice::from_ref(&top), &options);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        squeezed(&out.text),
        "wire from_second;\nmodule m;\nendmodule"
    );
    assert!(out.map.check().is_ok());

    let options = Options {
        include_paths: vec![first],
        ..Options::default()
    };
    assert_eq!(
        rendered_from_disk(&top, &options),
        [format!(
            "{}:1:1: error: cannot find the include file `kind.vh`",
            top.display()
        )]
    );
}

#[test]
fn a_line_directive_renames_what_follows_and_the_built_in_macros_follow_it() {
    let text = concat!(
        "initial $display(`__LINE__, `__FILE__);\n",
        "`line 100 \"other.v\" 0\n",
        "initial $display(`__LINE__, `__FILE__); // reports other.v:100\n",
        "initial $display(`__LINE__);\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert_eq!(
        squeezed(&out.text),
        "initial $display(1, \"top.v\");\ninitial $display(100, \"other.v\"); // reports other.v:100\ninitial $display(101);"
    );
    let error = Memory::new(&[("top.v", "`line 100 \"other.v\" 0\nwire x = `NOPE;\n")])
        .one("`line 100 \"other.v\" 0\nwire x = `NOPE;\n");
    assert!(
        error.diagnostics[0].primary.name == "other.v" && error.diagnostics[0].primary.line == 100
    );
    assert_eq!(
        error.diagnostics[0].to_string().lines().next(),
        Some("other.v:100:10: error: text macro `NOPE` is not defined")
    );
}

#[test]
fn line_directives_are_checked() {
    let memory = Memory::default();
    for bad in [
        "`line 1 \"f\" 3\n",
        "`line 1 f 2\n",
        "`line -12 \"f\" 0\n",
        "`line 1 \"f\"\n",
        "`line 1\n",
        "`line 1 \"f\" 0 extra\n",
    ] {
        assert!(memory.one(bad).has_errors(), "{bad}");
    }
    assert!(!memory.one("`line 1 \"f\" 0\n").has_errors());
}

#[test]
fn directives_for_later_stages_pass_through_unchanged_and_are_checked() {
    let text = concat!(
        "`timescale 10 ns / 100 ps\n",
        "`default_nettype none\n",
        "`celldefine\n",
        "`unconnected_drive pull1\n",
        "`nounconnected_drive\n",
        "`pragma foo a = 7, \"b\", (c, d)\n",
        "`begin_keywords \"1364-2005\"\n",
        "`end_keywords\n",
        "`resetall\n",
        "`default_decay_time infinite\n",
        "`default_trireg_strength 36\n",
        "`delay_mode_distributed\n",
        "`delay_mode_path\n",
        "`delay_mode_unit\n",
        "`delay_mode_zero\n",
        "module m;\n",
        "endmodule\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(out.text, text);
    let memory = Memory::default();
    for bad in [
        "`timescale 9 ns / 1 ps\n",
        "`timescale 1 ns / 10 ns\n",
        "`default_nettype bogus\n",
        "`unconnected_drive pull2\n",
        "`unconnected_drive\n",
        "`pragma\n",
        "`begin_keywords 1364-2005\n",
        "`resetall\nmodule m;\n`resetall\nendmodule\n",
        "`default_trireg_strength many\n",
        "`default_decay_time never\n",
    ] {
        assert!(memory.one(bad).has_errors(), "{bad}");
    }
    assert!(!memory.one("module m; endmodule\n`resetall\n").has_errors());
    assert!(!memory.one("`begin_keywords \"1800-2050\"\n").has_errors());
}

#[test]
fn preprocessing_for_elaboration_defers_only_resetall_placement() {
    let text = "module m;\n`resetall\n`default_nettype bogus\nendmodule\n";
    let loader = Memory::new(&[("top.sv", text)]);
    let files = [PathBuf::from("top.sv")];
    let options = Options::default();
    let standalone = preprocess_with(&loader, &files, &options);
    let deferred = iapyx_preproc::preprocess_for_elaboration(&loader, &files, &options);
    assert_eq!(standalone.diagnostics.len(), 2);
    assert_eq!(deferred.text, standalone.text);
    assert_eq!(
        deferred.malformed_directives,
        standalone.malformed_directives
    );
    assert_eq!(deferred.diagnostics.len(), 1);
    assert_eq!(
        deferred.diagnostics[0].to_string(),
        standalone.diagnostics[1].to_string()
    );
    assert!(deferred.diagnostics[0]
        .message
        .contains("malformed `default_nettype`"));
}

#[test]
fn malformed_directive_offsets_belong_to_the_emitted_text() {
    // The selected branch inserts a space before the first expansion.
    // The second expansion goes into a temporary buffer for the file name.
    let out = Memory::default().one(concat!(
        "`define BAD `default_nettype bogus\n",
        "`ifdef OFF\n",
        "`else`BAD\n",
        "`endif\n",
        "`include `BAD\n",
        "`default_nettype none\n",
    ));
    let tick = out.text.find("`default_nettype bogus").unwrap();
    assert_eq!(out.malformed_directives, [tick].into());
}

#[test]
fn the_next_token_on_a_directive_line_is_source() {
    let memory = Memory::default();
    for source in ["`nounconnected_drive pull0\n", "`delay_mode_zero extra\n"] {
        let out = memory.one(source);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(out.text, source);
    }
    let out = memory.one(concat!(
        "`resetall `define DECL module top; endmodule\n",
        "`default_nettype wire `ifdef MISSING\n",
        "bogus\n",
        "`else\n",
        "`unconnected_drive pull0 `DECL\n",
        "`endif\n",
    ));
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        out.text.split_whitespace().collect::<Vec<_>>(),
        "`resetall `default_nettype wire `unconnected_drive pull0 module top; endmodule"
            .split_whitespace()
            .collect::<Vec<_>>()
    );
    assert_eq!(
        memory.errors("`default_nettype wire module top;\n`resetall\nendmodule\n"),
        ["top.v:2:1: error: `resetall` is not allowed inside a design element"]
    );
}

#[test]
fn a_design_element_keyword_in_a_comment_or_a_string_opens_and_closes_nothing() {
    let memory = Memory::default();
    // Each ends with a `resetall after its last design element.
    for accepted in [
        "`resetall\nmodule m;\n// one interface per port\nendmodule\n`resetall\n",
        "`resetall\nmodule m;\ninitial $display(\"the interface is up\");\nendmodule\n`resetall\n",
        "module m;\n/* the ports of a\n   package */\nendmodule\n`resetall\n",
        // A comment on a directive's line, and a string a directive takes.
        "`resetall // before the first module\nmodule m;\nendmodule\n`resetall\n",
        "`default_nettype none /* in every module */\nmodule m;\nendmodule\n`resetall\n",
        "`pragma note \"module\"\nmodule m;\nendmodule\n`resetall\n",
        // A string literal a macro expands to, and a macro string.
        "`define UP \"the interface is up\"\nmodule m;\ninitial $display(`UP);\nendmodule\n`resetall\n",
        "`define STR(x) `\"module x`\"\nmodule m;\ninitial $display(`STR(a));\nendmodule\n`resetall\n",
        // A comment is no word between `extern` and the keyword it stands before.
        "extern /* declared elsewhere */ module e(input a);\nmodule m;\nendmodule\n`resetall\n",
    ] {
        let out = memory.one(accepted);
        assert!(!out.has_errors(), "{accepted}: {:?}", out.diagnostics);
    }
    // Inside a design element the directive is an error whatever a comment or
    // a string before it names: neither opens a second element nor closes the
    // one it stands in.
    for inside in [
        "module m;\n// one interface per port\n`resetall\nendmodule\n",
        "module m;\n// up to endmodule\n`resetall\nendmodule\n",
        "module m;\ninitial $display(\"endmodule\");\n`resetall\nendmodule\n",
    ] {
        assert_eq!(
            memory.errors(inside),
            ["top.v:3:1: error: `resetall` is not allowed inside a design element"],
            "{inside}"
        );
    }
}

#[test]
fn an_escaped_identifier_is_no_design_element_keyword() {
    let memory = Memory::default();
    // Each ends with a `resetall after its last design element, and the text
    // passes through as written.
    for accepted in [
        "module m; wire \\module ; endmodule\n`resetall\n",
        "module m; wire \\x.module ; endmodule\n`resetall\n",
        "module m; wire \\endmodule ; endmodule\n`resetall\n",
        // A comment opener or a quote inside the identifier hides nothing after it.
        "module m; wire \\a//b ; endmodule\n`resetall\n",
        "module m; wire \\a/*b*/ ; endmodule\n`resetall\n",
        "module m; wire \\a\"module ; endmodule\n`resetall\n",
    ] {
        let out = memory.one(accepted);
        assert!(!out.has_errors(), "{accepted}: {:?}", out.diagnostics);
        assert_eq!(out.text, accepted, "{accepted}");
    }
    // What a macro use inside the identifier expands to is part of it, and
    // nothing separates it from the identifier.
    for (expanded, text) in [
        (
            "`define FOO module\nmodule m; wire \\a`FOO ; endmodule\n`resetall\n",
            "module m; wire \\amodule ; endmodule\n`resetall",
        ),
        (
            "`define EMPTY\nmodule m; wire \\x`EMPTY-module ; endmodule\n`resetall\n",
            "module m; wire \\x-module ; endmodule\n`resetall",
        ),
        // A formal argument is substituted inside one as before.
        (
            "`define M(a) \\a[0] = 1;\nmodule m; wire z; initial `M(z); endmodule\n`resetall\n",
            "module m; wire z; initial \\z[0] = 1;; endmodule\n`resetall",
        ),
        (
            "`define FOO bar\nmodule top; wire \\x`FOO y; endmodule\n",
            "module top; wire \\xbar y; endmodule",
        ),
    ] {
        let out = memory.one(expanded);
        assert!(!out.has_errors(), "{expanded}: {:?}", out.diagnostics);
        assert_eq!(squeezed(&out.text), text, "{expanded}");
    }
    // Inside a design element the directive is still an error, whatever an
    // escaped identifier before it names: neither opens a second element nor
    // closes the one it stands in.
    for (inside, at) in [
        (
            "module m; wire \\endmodule ;\n`resetall\nendmodule\n",
            "top.v:2:1",
        ),
        (
            "module m;\nwire \\module ;\n`resetall\nendmodule\n",
            "top.v:3:1",
        ),
        (
            "module m;\nwire \\x.module ;\n`resetall\nendmodule\n",
            "top.v:3:1",
        ),
        (
            "module m;\nwire \\a//b ;\n`resetall\nendmodule\n",
            "top.v:3:1",
        ),
        (
            "module m;\nwire \\a\"module ;\n`resetall\nendmodule\n",
            "top.v:3:1",
        ),
        (
            "`define FOO endmodule\nmodule m; wire \\`FOO ;\n`resetall\nendmodule\n",
            "top.v:3:1",
        ),
        (
            "`define K endmodule\n`define M(a) \\a[0] = 1;\nmodule m;\ninitial `M(`K);\n`resetall\nendmodule\n",
            "top.v:5:1",
        ),
    ] {
        assert_eq!(
            memory.errors(inside),
            [format!("{at}: error: `resetall` is not allowed inside a design element")],
            "{inside}"
        );
    }
}

#[test]
fn a_block_comment_that_runs_past_the_line_ends_a_directive_at_its_first_line_break() {
    let memory = Memory::default();
    let text = "`timescale 1ns/1ps /* a */ module m; // `resetall\nendmodule\n";
    let out = memory.one(text);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(out.text, text);
    let module = out.text.find("module").unwrap();
    assert_eq!(out.map.position(module).unwrap().to_string(), "top.v:1:28");

    let out = memory.one("`timescale 1ns/1ps /* a\nb */ module m; endmodule\n");
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(out.text, "`timescale 1ns/1ps \n module m; endmodule\n");
    assert!(out.map.check().is_ok());
    let module = out.text.find("module").unwrap();
    assert_eq!(out.map.position(module).unwrap().to_string(), "top.v:2:6");

    let out = sources(
        &[
            (
                "top.v",
                concat!(
                    "`include \"inc.vh\" /* a\n",
                    "b */ module m; wire w = `INC; endmodule\n",
                ),
            ),
            ("inc.vh", "`define INC 7\n"),
        ],
        Options::default(),
        &["top.v"],
    );
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(squeezed(&out.text), "module m; wire w = 7; endmodule");

    let out =
        memory.one("`define FOO\n`ifdef FOO /* a\nb */ wire y;\n`endif\nmodule m; endmodule\n");
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    let lines: Vec<&str> = out.text.lines().collect();
    assert_eq!(lines.len(), 5, "{:?}", lines);
    assert_eq!(lines[2], " wire y;", "{:?}", lines);
    assert_eq!(lines[4], "module m; endmodule", "{:?}", lines);

    let out = memory.one("`define FOO 1\n`ifdef NOPE\n`elsif FOO /* a\nb */ && 1\nwire y;\n`endif\nmodule m; endmodule\n");
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(squeezed(&out.text), "&& 1\nwire y;\nmodule m; endmodule");

    let out = memory.one("`celldefine /* a\nb */ module m; endmodule\n");
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(out.text, "`celldefine \n module m; endmodule\n");
}

#[test]
fn a_block_comment_before_a_directive_argument_ends_the_directive_without_it() {
    let memory = Memory::default();
    for (text, message, after) in [
        (
            "`timescale /* a\nb */ 1ns/1ps\nmodule m; endmodule\n",
            "malformed `timescale` directive: expected 1, 10 or 100",
            "1ns/1ps",
        ),
        (
            "`timescale 1ns /* a\nb */ / 1ps\nmodule m; endmodule\n",
            "malformed `timescale` directive: expected `/` between the unit and the precision",
            "/ 1ps",
        ),
        (
            "`default_nettype /* a\nb */ wire\nmodule m; endmodule\n",
            "malformed `default_nettype` directive: expected a net type",
            "wire",
        ),
        (
            "`ifdef /* a\nb */ NOPE\n`endif\nmodule m; endmodule\n",
            "`ifdef` needs a macro name",
            "NOPE",
        ),
        (
            "`ifndef /* a\nb */ NOPE\n`endif\nmodule m; endmodule\n",
            "`ifndef` needs a macro name",
            "NOPE",
        ),
        (
            "`undef /* a\nb */ FOO\nmodule m; endmodule\n",
            "`undef` needs a macro name",
            "FOO",
        ),
        (
            "`include /* a\nb */ \"inc.vh\"\nmodule m; endmodule\n",
            "expected a file name in quotes after `include`",
            "\"inc.vh\"",
        ),
        (
            "`line 1 /* a\nb */ \"f\" 0\nmodule m; endmodule\n",
            "`line` needs a file name in quotes",
            "\"f\" 0",
        ),
    ] {
        let out = memory.one(text);
        let errors: Vec<String> = out
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(ToString::to_string)
            .collect();
        assert!(
            errors[0].starts_with("top.v:1:") && errors[0].contains(message),
            "{text:?}: {errors:?}"
        );
        let lines: Vec<&str> = out.text.lines().collect();
        assert_eq!(lines[1].trim(), after, "{text:?}: {lines:?}");
        assert_eq!(
            lines.last(),
            Some(&"module m; endmodule"),
            "{text:?}: {lines:?}"
        );
        assert!(out.map.check().is_ok(), "{text:?}");
    }
}

#[test]
fn a_block_comment_on_a_directive_line_that_never_closes_is_reported_where_it_starts() {
    let memory = Memory::default();
    for (text, at, output) in [
        (
            "`begin_keywords \"1800-2012\" /* note\nmodule m; endmodule\n",
            "top.v:1:29",
            "`begin_keywords \"1800-2012\" \n\n",
        ),
        (
            "`timescale 1ns/1ps /* note\nmodule m; endmodule\n",
            "top.v:1:20",
            "`timescale 1ns/1ps \n\n",
        ),
        (
            "`celldefine /* note\nmodule m; endmodule\n",
            "top.v:1:13",
            "`celldefine \n\n",
        ),
        (
            "`default_nettype /* note\nmodule m; endmodule\n",
            "top.v:1:18",
            "`default_nettype \n\n",
        ),
        (
            "`ifdef FOO /* note\nmodule m; endmodule\n",
            "top.v:1:12",
            "\n\n",
        ),
        (
            "`undef FOO /* note\nmodule m; endmodule\n",
            "top.v:1:12",
            "\n\n",
        ),
        (
            "`include \"inc.vh\" /* note\nmodule m; endmodule\n",
            "top.v:1:19",
            "\n\n",
        ),
        (
            "`line 1 \"f\" 0 /* note\nmodule m; endmodule\n",
            "top.v:1:15",
            "\n\n",
        ),
        (
            "`define M 1 /* note\nmodule m; endmodule\n",
            "top.v:1:13",
            "\n\n",
        ),
        (
            "`define M(a = 1 /* note\nmodule m; endmodule\n",
            "top.v:1:17",
            "\n\n",
        ),
        (
            "`define /* note\nmodule m; endmodule\n",
            "top.v:1:9",
            "\n\n",
        ),
    ] {
        let out = memory.one(text);
        let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
        assert!(
            rendered.iter().any(|diagnostic| diagnostic
                == &format!("{at}: error: a block comment that starts here is never closed")),
            "{text:?}: {rendered:?}"
        );
        assert_eq!(out.text, output, "{text:?}: {:?} in {rendered:?}", out.text);
        assert!(out.map.check().is_ok(), "{text:?}");
    }

    let out = memory.one("`define FOO\n`ifdef NOPE\n`elsif FOO /* note\nmodule m; endmodule\n");
    assert!(
        out.diagnostics.iter().any(|d| d.to_string()
            == "top.v:3:12: error: a block comment that starts here is never closed"),
        "{:?}",
        out.diagnostics
    );
}

#[test]
fn a_conditional_in_skipped_text_keeps_its_nesting_across_such_a_comment() {
    let memory = Memory::default();
    let out = memory.one(
        "`ifdef NOPE\n`ifdef /* a\nb */ FEATURE\nwire x;\n`endif\n`endif\nmodule m; endmodule\n",
    );
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    let lines: Vec<&str> = out.text.lines().collect();
    assert_eq!(lines.len(), 7, "{:?}", lines);
    assert_eq!(lines[6], "module m; endmodule", "{:?}", lines);

    let out =
        memory.one("`ifdef NOPE\n`define X /* a\n`endif\nb */\n`endif\nmodule m; endmodule\n");
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    let lines: Vec<&str> = out.text.lines().collect();
    assert_eq!(lines.len(), 6, "{:?}", lines);
    assert_eq!(lines[5], "module m; endmodule", "{:?}", lines);
    assert_eq!(out.macros, Vec::<String>::new());

    assert!(memory
        .errors("`ifdef NOPE\n`ifdef\n`endif\n`endif\nmodule m; endmodule\n")
        .iter()
        .any(|e| e.contains("`endif` without a matching")));

    let out = memory.one("`ifdef NOPE\n/* never closed\n`endif\nmodule m; endmodule\n");
    let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
    assert!(
        rendered
            .iter()
            .any(|d| d == "top.v:2:1: error: a block comment that starts here is never closed"),
        "{rendered:?}"
    );
    assert!(
        rendered.iter().any(|d| d.contains("has no `endif`")),
        "the `endif` inside the comment must not end the group: {rendered:?}"
    );
    assert_eq!(out.text, "\n\n\n\n", "{rendered:?}");
    assert!(out.map.check().is_ok());

    for (text, at) in [
        (
            "`ifdef NOPE\nwire x; /* never closed\n`endif\nmodule m; endmodule\n",
            "top.v:2:9",
        ),
        (
            "`define FOO\n`ifdef FOO\n`elsif BAR /* never closed\n`endif\nmodule m; endmodule\n",
            "top.v:3:12",
        ),
        (
            "`ifdef NOPE\n`ifdef NOPE2\n`else /* never closed\n`endif\n`endif\nmodule m; endmodule\n",
            "top.v:3:7",
        ),
        (
            "`ifdef NOPE\n`ifdef NOPE2\n`endif /* never closed\n`endif\nmodule m; endmodule\n",
            "top.v:3:8",
        ),
    ] {
        let out = memory.one(text);
        let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
        assert!(
            rendered.iter().any(|d| d
                == &format!("{at}: error: a block comment that starts here is never closed")),
            "{text:?}: {rendered:?}"
        );
        assert!(!out.text.contains("module m"), "{text:?}: {:?}", out.text);
        assert!(out.map.check().is_ok(), "{text:?}");
    }
}

#[test]
fn files_on_the_command_line_share_one_macro_table() {
    let out = sources(
        &[
            ("a.v", "`define SHARED 1\n"),
            ("b.v", "wire [`SHARED] w;\n"),
        ],
        Options::default(),
        &["a.v", "b.v"],
    );
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(squeezed(&out.text), "wire [1] w;");
    let defines = Options {
        defines: vec![
            ("WIDTH".to_owned(), "8".to_owned()),
            ("FLAG".to_owned(), String::new()),
        ],
        ..Options::default()
    };
    let out = Memory::new(&[(
        "top.v",
        "wire [`WIDTH-1:0] w;\n`ifdef FLAG\nwire f;\n`endif\n",
    )])
    .run(defines, &["top.v"]);
    assert_eq!(squeezed(&out.text), "wire [8-1:0] w;\nwire f;");
}

#[test]
fn a_root_file_that_cannot_be_read_is_reported_by_name_and_the_other_roots_are_read() {
    let locked = Locked {
        readable: Memory::new(&[("top.v", "module m;\nendmodule\n")]),
        unreadable: &["missing.v"],
    };
    for (files, text) in [
        (vec!["missing.v"], ""),
        (vec!["missing.v", "top.v"], "module m;\nendmodule"),
        (vec!["top.v", "missing.v"], "module m;\nendmodule"),
    ] {
        let out = run(&locked, Options::default(), &files);
        let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
        assert_eq!(
            rendered,
            ["missing.v: error: cannot read missing.v: permission denied"],
            "{files:?}"
        );
        assert_eq!(out.diagnostics[0].primary.path, PathBuf::from("missing.v"));
        assert!(out.diagnostics[0].primary.span.is_none(), "{files:?}");
        assert_eq!(squeezed(&out.text), text, "{files:?}");
        assert!(out.map.check().is_ok(), "{files:?}");
    }
}

#[test]
fn a_root_file_missing_from_disk_is_an_error_not_a_panic() {
    let missing = std::env::temp_dir().join("iapyx-preproc-no-such-file.v");
    assert!(!missing.exists());
    let out = preprocess(std::slice::from_ref(&missing), &Options::default());
    assert_eq!(out.text, "");
    let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(rendered.len(), 1, "{rendered:?}");
    assert!(
        rendered[0].starts_with(&format!(
            "{}: error: cannot read {}: ",
            missing.display(),
            missing.display()
        )),
        "{rendered:?}"
    );
    assert_eq!(out.diagnostics[0].primary.path, missing);
}

#[test]
fn every_output_byte_maps_to_a_file_position_through_the_expansion() {
    let text = concat!("`define PAIR(a,b) [a..b]\n", "wire `PAIR(3,\n4) x;\n",);
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert!(out.map.check().is_ok());
    assert_eq!(out.map.origin(0).map(|o| o.expansion), Some(None));
    let wire = out.text.find("wire").unwrap();
    let position = out.map.position(wire).unwrap();
    assert_eq!(position.to_string(), "top.v:2:1");
    let bracket = out.text.find('[').unwrap();
    let origin = out.map.origin(bracket).unwrap();
    assert!(origin.expansion.is_some());
    let definition = out.map.position_at(origin);
    assert_eq!(definition.to_string(), "top.v:1:19");
    let three = out.text.find('3').unwrap();
    let argument = out.map.position(three).unwrap();
    assert_eq!(argument.to_string(), "top.v:2:12");
    assert_eq!(
        argument.span.map(|span| span.start),
        Some(out.map.origin(three).unwrap().span.start)
    );
    let expansion = out.map.expansion(origin.expansion.unwrap());
    assert_eq!(expansion.name, "PAIR");
    let use_site = out.map.sources().origin_position(expansion.use_site);
    assert_eq!(use_site.to_string(), "top.v:2:6");
    assert_eq!(
        out.map.sources().position(expansion.definition).to_string(),
        "top.v:1:9"
    );
}

#[test]
fn macro_argument_chunks_preserve_literal_origins_and_map_a_space_to_its_first_run() {
    let text = concat!(
        "`define ID(x=left/*default*/right) x\n",
        "`define WRAP(arg) `ID(+arg-)\n",
        "`ID()\n",
        "`WRAP(word/*first*/\ttail)\n",
    );
    let out = Memory::default().one(text);
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(squeezed(&out.text), "left right\n+word tail-");
    let source_of = |offset| {
        let span = out.map.origin(offset).unwrap().span;
        &text[span.start as usize..span.end as usize]
    };
    let default_space = out.text.find(" right").unwrap();
    assert_eq!(source_of(default_space), "/*default*/");

    // The inner call reads '+word' across two origins, then folds the
    // spaces from the comment and tab into one.
    let word = out.text.find("word").unwrap();
    assert_eq!(source_of(word), "word");
    assert_eq!(source_of(word + "word".len()), "/*first*/");
    assert_eq!(source_of(out.text.find("tail").unwrap()), "tail");
}

#[test]
fn an_unclosed_comment_in_an_include_macro_use_reports_the_unclosed_argument_list() {
    let out = sources(
        &[
            ("top.v", "`define FILE(x) \"inc.vh\"\n`include `FILE(/*"),
            ("inc.vh", ""),
        ],
        Options::default(),
        &["top.v"],
    );
    let messages: Vec<_> = out.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["the argument list of a macro use is never closed"]
    );
}

#[test]
fn a_diagnostic_inside_an_expansion_names_the_use_and_the_definition() {
    let text = concat!(
        "`define BROKEN(x) `\"never closed: x\n",
        "`define WRAPPER(x) `BROKEN(x)\n",
        "module m;\n",
        "initial `WRAPPER(1);\n",
        "endmodule\n",
    );
    let out = Memory::new(&[("top.v", text)]).one(text);
    let rendered: Vec<String> = out.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(rendered.len(), 1, "{rendered:#?}");
    let lines: Vec<&str> = rendered[0].lines().collect();
    assert_eq!(
        lines[0],
        "top.v:1:19: error: a macro string that starts with `\" is never closed"
    );
    assert_eq!(
        lines[1],
        "top.v:2:20: note: in this expansion of macro `BROKEN'"
    );
    assert_eq!(lines[2], "top.v:1:9: note: macro `BROKEN' defined here");
    assert_eq!(
        lines[3],
        "top.v:4:9: note: in this expansion of macro `WRAPPER'"
    );
    assert_eq!(lines[4], "top.v:2:9: note: macro `WRAPPER' defined here");

    let nested = concat!(
        "`define INNER `NOPE\n",
        "`define OUTER `INNER\n",
        "`define TOP `OUTER\n",
        "`TOP\n",
    );
    let out = Memory::new(&[("top.v", nested)]).one(nested);
    assert_eq!(
        out.diagnostics[0].to_string(),
        concat!(
            "top.v:1:15: error: text macro `NOPE` is not defined\n",
            "top.v:2:15: note: in this expansion of macro `INNER'\n",
            "top.v:1:9: note: macro `INNER' defined here\n",
            "top.v:3:13: note: in this expansion of macro `OUTER'\n",
            "top.v:2:9: note: macro `OUTER' defined here\n",
            "top.v:4:1: note: in this expansion of macro `TOP'\n",
            "top.v:3:9: note: macro `TOP' defined here"
        )
    );
}

#[test]
fn a_parser_error_at_an_output_offset_is_reported_through_the_map() {
    let text = "`define BAD )\nmodule m;\nwire w = `BAD ;\nendmodule\n";
    let out = Memory::new(&[("top.v", text)]).one(text);
    let offset = out.text.find(')').unwrap();
    let diagnostic = out
        .map
        .diagnostic(Severity::Error, offset, "syntax error")
        .unwrap();
    assert_eq!(
        diagnostic.to_string(),
        "top.v:1:13: error: syntax error\ntop.v:3:10: note: in this expansion of macro `BAD'\ntop.v:1:9: note: macro `BAD' defined here"
    );
}

#[test]
fn a_macro_is_not_expanded_inside_its_own_expansion_and_nesting_is_bounded() {
    let memory = Memory::default();
    let self_reference = memory.one("`define SELF SELF\n`define G(x) `G(x)\nwire `SELF, `G(1);\n");
    assert!(
        !self_reference.has_errors(),
        "{:?}",
        self_reference.diagnostics
    );
    assert_eq!(squeezed(&self_reference.text), "wire SELF, G(1);");
    let mutual = memory.one("`define A B\n`define B A\nwire `A, `B;\n");
    assert!(!mutual.has_errors(), "{:?}", mutual.diagnostics);
    let mut chain = String::new();
    for index in 0..600 {
        chain.push_str(&format!("`define M{index} `M{}\n", index + 1));
    }
    chain.push_str("`define M600 end\nwire `M0;\n");
    let deep = memory.one(&chain);
    assert!(deep.has_errors());
    assert!(deep
        .diagnostics
        .iter()
        .any(|d| d.message.contains("nested too deeply")));
    let options = Options {
        max_output: 64,
        ..Options::default()
    };
    let huge = Memory::new(&[(
        "top.v",
        "`define BIG aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nwire `BIG;\n",
    )])
    .run(options, &["top.v"]);
    assert!(huge
        .diagnostics
        .iter()
        .any(|d| d.message.contains("grew past the limit")));
    assert!(huge.text.len() <= 64);
}

#[test]
fn comments_strings_and_unicode_pass_through_untouched() {
    let text = "/* c */ module m /* `NOPE \" */ ; // `NOPE\ninitial $display(\"`NOPE /* \\\" */\");\nwire π;\nendmodule\n";
    let out = Memory::new(&[("top.v", text)]).one(text);
    assert!(!out.has_errors(), "{:?}", out.diagnostics);
    assert_eq!(out.text, text);
    assert!(out.map.check().is_ok());
    let pi = out.text.find("π").unwrap();
    assert_eq!(out.map.position(pi).unwrap().column, 6);
}

#[test]
fn source_that_is_not_utf8_is_reported_by_name() {
    struct Bytes;
    impl Loader for Bytes {
        fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
            Ok(match path.to_string_lossy().as_ref() {
                "bad.v" => vec![b'w', 0xff],
                "top.v" => b"`include \"bad.v\"\n".to_vec(),
                _ => b"ok".to_vec(),
            })
        }

        fn exists(&self, path: &Path) -> bool {
            matches!(path.to_string_lossy().as_ref(), "bad.v" | "top.v")
        }
    }
    for (files, text) in [(vec!["bad.v"], ""), (vec!["good.v", "bad.v"], "ok\n")] {
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        let out = preprocess_with(&Bytes, &files, &Options::default());
        assert_eq!(
            out.diagnostics[0].to_string(),
            "bad.v: error: bad.v is not UTF-8 text"
        );
        assert_eq!(out.diagnostics[0].primary.path, PathBuf::from("bad.v"));
        assert!(out.diagnostics[0].primary.span.is_none());
        assert_eq!(out.text, text);
    }
    let out = preprocess_with(&Bytes, &[PathBuf::from("top.v")], &Options::default());
    assert_eq!(
        out.diagnostics[0].to_string(),
        "top.v:1:1: error: bad.v is not UTF-8 text"
    );
}

#[test]
fn deeply_nested_pragma_expressions_are_an_error_not_a_stack_overflow() {
    let memory = Memory::default();
    let text = format!("`pragma p {}\n", "(".repeat(100_000));
    let out = memory.one(&text);
    assert!(out.has_errors());
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.message.contains("nests deeper")),
        "{:?}",
        out.diagnostics
    );
    let fine = format!("`pragma p {}1{}\n", "(".repeat(50), ")".repeat(50));
    assert!(!memory.one(&fine).has_errors());
}

#[test]
fn nested_macro_uses_are_an_error_not_a_stack_overflow() {
    // Runs on a default-size (2 MiB) thread, as the test harness does.
    let n = 3000;
    let open = "`A(".repeat(n);
    let close = ")".repeat(n);
    let open_s = "`S(".repeat(n);
    let memory = Memory::default();
    for text in [
        format!("`define A(x) x\nmodule t; wire w = {open}1{close}; endmodule\n"),
        format!("`define S(x) `\"x`\"\nmodule t; wire w = {open_s}1{close}; endmodule\n"),
        format!("`define A(x) x\n`ifdef NOPE\n`elsif A {open}1{close}\n`endif\n"),
    ] {
        let out = memory.one(&text);
        assert!(out.has_errors());
        assert!(
            out.diagnostics
                .iter()
                .any(|d| d.message.contains("nested too deeply")),
            "{:?}",
            out.diagnostics
        );
    }
}

#[test]
fn an_offset_inside_a_multi_byte_character_is_mapped_to_that_character() {
    let text = "wire \u{3c0}x;\n";
    let out = Memory::default().one(text);
    let pi = out.text.find('\u{3c0}').unwrap();
    let at = out.map.position(pi).unwrap();
    assert_eq!(
        out.map.position(pi + 1).unwrap().to_string(),
        at.to_string()
    );
    assert!(out.map.position(pi + 2).is_some());
}
