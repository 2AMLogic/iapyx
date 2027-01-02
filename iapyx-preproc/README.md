Compiler directives resolved (IEEE 1364-2005 §19, IEEE 1800-2017 clause 22):
text macros with arguments and defaults, includes, conditionals, and a
source map from every byte of the result to the file, line and column it
came from.

# iapyx-preproc

The preprocessing stage of [iapyx](https://github.com/2AMLogic/iapyx),
written from the IEEE standards. It takes source text and gives the parser
text with every directive resolved, in which every position still names the
file, line and column it came from, through any number of macro expansions.

## What it does

| Directive | Resolved here |
|---|---|
| `` `define ``, `` `undef ``, `` `undefineall `` | yes |
| `` `ifdef ``, `` `ifndef ``, `` `elsif ``, `` `else ``, `` `endif `` | yes |
| `` `include `` | yes: the file is read and inlined |
| `` `line ``, `` `__FILE__ ``, `` `__LINE__ `` | yes |
| `` `timescale ``, `` `default_nettype ``, `` `celldefine ``, `` `endcelldefine ``, `` `unconnected_drive ``, `` `nounconnected_drive ``, `` `begin_keywords ``, `` `end_keywords ``, `` `pragma ``, `` `resetall ``, `` `default_decay_time ``, `` `default_trireg_strength ``, `` `delay_mode_distributed ``, `` `delay_mode_path ``, `` `delay_mode_unit ``, `` `delay_mode_zero `` | checked, then passed through for the parser |

A directive may appear anywhere a token can, including inside a line, as
`` wire a `ifdef FEATURE , b `endif ; `` does; the preprocessor keeps the
line structure of the input, so a diagnostic on an untouched line still
names the line the user wrote.

For a directive passed through with a fixed number of operands, scanning
resumes as soon as those operands are complete (IEEE 1364-2005 §19, IEEE
1800-2017 §22). For example, `` `default_nettype none `resetall `` restores
implicit wires. A macro call, conditional, definition or module can start
there too. An invalid operand such as `` `unconnected_drive pull2 `` is a
preprocessing error. In `` `nounconnected_drive pull0 `` the parser sees
`pull0` as the next token and reports it if it is out of place.

| Directive passed through | Last part of the directive |
|---|---|
| `` `resetall ``, `` `celldefine ``, `` `endcelldefine ``, `` `nounconnected_drive ``, `` `end_keywords ``, all four `` `delay_mode_* `` forms | the directive name |
| `` `default_nettype ``, `` `unconnected_drive `` | the net type or `none`, or the drive value |
| `` `begin_keywords `` | the closing quote of the version |
| `` `timescale `` | the precision unit |
| `` `default_decay_time ``, `` `default_trireg_strength `` | the integer, or `infinite` for decay time |
| `` `pragma `` | the end of the line |

A block comment on a directive's line that closes on that line is part of
the line. One that runs past the line ends the directive at its first line
break, as both references read it (IEEE 1364-2005 §19): the comment is still
a comment up to its `*/`, and the text after that is source, on the line it
was written on, so

```verilog
`timescale 1ns/1ps /* a
b */ module m; endmodule
```

is a timescale followed by a module. A block comment that never closes on a
directive's line is the error `a block comment that starts here is never
closed`, where the comment starts. The text of a `` `define `` reads a block
comment whole, whatever lines it spans, as Verilator does. In conditional
text that is skipped a comment is still a comment: one that never closes, on
a nested directive's line or in the skipped text, is reported the same way.

Macros follow §19.3.1 and the `define` clause of IEEE 1800: a formal
argument is substituted where it stands as a whole word, in ordinary text
and in a `` `" `` macro string, never as part of a longer identifier, and
never inside an ordinary string literal; a one-line comment is not part of
the text, a block comment becomes one space; `` `` `` joins what it stands
between; an omitted or empty actual argument takes its formal's default;
`` `MACRO `` for a macro with a parameter list is an error, parentheses or
not; a macro is not expanded inside its own expansion. An actual argument is
expanded before it is substituted, so `` `CAT(`ONE,2) `` pastes the
expansion of `` `ONE ``.

`` `ifdef ``, `` `ifndef `` and `` `elsif `` each read one macro name and test
whether it is defined (IEEE 1800-2017 §22.6). The rest of the line belongs
to the branch. With `B` defined and `A` undefined, the line
`` `ifdef A wire x; `elsif B wire y; `endif `` keeps `wire y;`. Even if
`B` expands to `0`, `` `elsif B - 1 `` in that group keeps `- 1`.

Parentheses in a `` `pragma `` expression nest at most 256 levels deep.
Deeper nesting is an error. Macro uses, including uses nested in a macro's
arguments, and `` `include `` files nest at most 256 levels (`MAX_DEPTH`).
Beyond that the preprocessor reports ``macros or files are nested too
deeply``. Icarus Verilog and Verilator accept some programs nested deeper
than that.

The standard says an `` `include `` file is found by the tool's own search
(IEEE 1364-2005 §19.6, IEEE 1800-2017 §22.4); this one searches, in order,
the path as written, the directory of the including file, then each `-I`
directory. The `<file>` form searches the `-I` directories alone. If a
directory has the include's name, the search continues. The filesystem
loader reads regular files and accepts the Unix null device, including
symbolic links to it, as an empty file. Any other special file, a named
pipe for one, ends the search and is an error at the directive. Both
references end the search there too, but neither reports an error: a named
pipe nothing writes to blocks them and `/dev/zero` is read without end. The
differential record below has the measurement.

A file that cannot be read, whether named on the command line or found by
an `` `include ``, is an error that names it and the reason: at the
`` `include `` for the latter, and by its path alone for a file of the
command line, which has no line to point at. The other files are still
preprocessed.

## The source map

[`Preprocessed`] holds the text and its [`SourceMap`]. For any byte offset,
[`SourceMap::position`](SourceMap) gives the file, line and
column, and [`SourceMap::locate`](SourceMap) adds every macro
expansion the byte sits in, innermost first, each naming where the macro was
used and where it was defined. A parser that finds an error at an offset
calls [`SourceMap::diagnostic`](SourceMap) and gets a
[`Diagnostic`] with that chain as notes:

```text
top.v:4:9: error: a macro string that starts with `" is never closed
top.v:3:9: note: in this expansion of macro `WRAPPER'
top.v:2:9: note: macro `WRAPPER' defined here
```

A `` `line `` directive changes what the lines after it report themselves
as, in diagnostics and in `` `__LINE__ `` and `` `__FILE__ ``, while the
span still points at the text that was read.

[`Preprocessed::malformed_directives`] records the byte offset in the output
of each directive passed through with a syntax error. Later stages can
match a diagnostic to one expansion even when several expansions point
back to the same macro definition.

Standalone preprocessing checks `` `resetall `` placement by counting the
keywords that open and close design elements. [`preprocess_for_elaboration`]
leaves that check to the caller. Elaboration uses the parsed declarations
and the file's language to report each misplaced reset once, including one
between a closing keyword and its label (IEEE 1800-2017 §22.3, §A.1.2).

## Command line

```sh
cargo run -p iapyx-preproc -- -I include -D WIDTH=8 top.v -o top.pp.v
```

`iapyx-preproc [options] file...` writes the preprocessed text to `-o` or
stdout, diagnostics to stderr, and exits 1 when any error was reported.
`-D NAME` and `-D NAME=VALUE` define a macro first, `-I DIR` adds an
include directory, `--dump-map FILE` writes where every run of the output
came from.

## Tests and the differential record

`tests/preprocess.rs` runs every directive on in-memory sources and checks
the map and the diagnostics. Its filesystem tests also check which files an
`` `include `` can read. `tests/differential.rs` preprocesses thirty-three
programs this crate, `iverilog -E` and `verilator -E` all accept (thirty-two
on non-Unix hosts), and compares the token sequences. The last program
includes `/dev/null` and runs only on Unix. Both references refuse to
compile eight more programs, and this crate reports each one. Five have a
block comment that never closes. Three have a `` `resetall `` inside a module,
twice after an escaped identifier and once after the module opens on a
`` `default_nettype `` line.

The original twenty-two programs were run on 2026-12-15 against
Icarus Verilog 13.0 (stable) and Verilator 5.054 and match both references
except where recorded below. The two programs added on 2026-12-21 cover a
design-element keyword in a comment and in a string literal; the five added
after them cover an escaped identifier. The null-device include was also
added on 2026-12-21. Three more programs check that a declaration, a
subtraction and a token boundary survive on the same line as `` `elsif ``.
The `pinned-oracles` CI job runs every program against the pinned versions.

The conformance suite's tests tagged `preprocessing` (100 of them at the
pinned revision) pass 100 for 100 through `iapyx-preproc`, where the same
selection gives Icarus Verilog 98 and Verilator 96. With `-E` both accept a
`` `resetall `` inside a module and an unterminated string in macro text,
and Verilator accepts `` `pragma `` without a name. The command is in
[`tools/conformance/README.md`](../tools/conformance/README.md).

The [directive boundary tests](../iapyx/tests/elaboration_differential/directive_boundaries.rs)
also compile the original file in both references and run it through
preprocessing, parsing and elaboration here. The tests compare the text
after a directive on the same line and on the next line.

### Recorded disagreements with the references

- Given `` `timescale 1ns/1ps `` followed on the same line by a module or
  `` `default_nettype none ``, Icarus Verilog and iapyx read both. Verilator
  reports a precision syntax error. We end the directive at the precision
  (IEEE 1364-2005 §19, IEEE 1800-2017 §22).
- We apply the same operand rule to the legacy directives in the table.
  Both references lose the following text after `` `default_decay_time 50 ``
  or `` `default_decay_time infinite ``. Icarus Verilog does so after
  `` `default_trireg_strength 36 `` and all four delay modes too. Verilator
  reports the strength directive as unsupported and reads the next token
  after a delay mode. The [comparison](../docs/elaboration-coverage/disagreements/1460-directive-boundaries.md)
  records how each choice affects the module and its implicit net.

- Icarus Verilog substitutes a formal argument inside an ordinary string
  literal. The `` `" `` macro string is the standard's way to allow that;
  Verilator and this crate leave the literal as written.
- Verilator accepts `` `elsif (B && C) `` and takes that branch when both
  macros are defined and no earlier branch was taken. For
  `` `elsif `B > 4 `` it takes the `` `else `` branch. Icarus Verilog and
  this crate report a missing macro name in both cases (IEEE 1800-2017
  §22.6).
- A backtick inside an escaped identifier: with `` `define FOO bar ``,
  `` wire \x`FOO y `` gives `` wire \xbar y `` in Icarus Verilog and this
  crate, while Verilator leaves `` \x`FOO `` as written.
  IEEE 1364-2005 §3.7.1 ends an escaped identifier at whitespace and lets
  it hold any printable character, which leaves whether a `` ` `` inside
  one starts a macro use to the tool. A formal argument is substituted
  inside one the same way in all three: `` `M(z) `` for
  `` `define M(a) \a[0] = 1; `` gives `` \z[0] = 1; ``.
- Icarus Verilog warns on an undefined macro and expands it to nothing; this
  crate reports an error, as Verilator does when it compiles.
- A block comment that runs over several lines inside a `define` (IEEE
  1364-2005 §19.3.1 says a block comment is one space in macro text and not
  whether one that spans lines ends the text): Icarus Verilog ends the macro
  text at the comment's first line, Verilator and this crate replace the
  whole comment with one space. Before the macro's name, Icarus Verilog
  reports a malformed `define` where Verilator and this crate read the name
  after the comment.
- A block comment that runs over several lines before the argument of
  `` `ifdef ``, `` `ifndef ``, `` `undef `` or `` `elsif ``: Icarus Verilog
  and this crate end the directive at the comment's first line break and
  report the missing argument, Verilator reads the argument after the
  comment. After the macro name of an `` `elsif `` all three keep the text
  following the comment when the branch is taken.
- A block comment on a directive line that never closes: Icarus Verilog ends
  the text of a `define` there with a warning and elsewhere notices nothing
  until a module is missing, Verilator and this crate report an error. For
  such a program `iverilog -E` alone succeeds, so the differential test has
  both references compile it instead.
- A block comment that never closes in conditional text that is skipped, so
  that the group's `` `endif `` falls inside it: all three refuse the
  program, and each names something else. Icarus Verilog reports the group's
  missing `` `endif ``, at the `` `ifdef ``; Verilator reports the comment
  and the `` `ifdef `` left open, both at the end of the file; this crate
  reports the comment where it starts, as for a directive line, and the
  missing `` `endif `` as a warning.
- Icarus Verilog does not read ``` `` ``` as a paste outside its own narrow
  cases (``` `W``_x ``` becomes `` 8"" ``) and does not accept
  `` `include <file> ``. Verilator and this crate do.
- Two macros that expand to each other stop one step apart in both
  references (`` `A `` gives `B` when `` `define A B `` and `` `define B A ``);
  this crate leaves the name the recursion comes back to, as it does for a
  macro that uses itself.
- Whitespace inside a macro string built from an argument that spans lines:
  Icarus Verilog folds it to one space, Verilator and this crate keep the
  argument's own spaces and fold the line break into one.

### Includes of special files

Neither reference finishes an `` `include `` of a named pipe or of
`/dev/zero`, so the cases below are not differential programs. Each case
was run on 2026-12-23 on Linux against Icarus Verilog 13.0 (stable) and
Verilator 5.054 with the flags the differential test uses, bounded by
`timeout 20` and `ulimit -v 4000000`, and every run gave the verdict below;
a regular file through the same limits preprocessed normally. Icarus
Verilog got the quoted form, as it does not accept `` `include <file> ``.
In (d) the earlier `-I` directory holds the special file under the
include's name and the later one a regular file of that name.

| The include names | Icarus Verilog | Verilator | This crate |
|---|---|---|---|
| (a) a named pipe nothing writes to | blocks in `open`; killed at 20 s | blocks in `open`; killed at 20 s | error at the directive |
| (b) a named pipe a process writes to | reads it; exit 0 | blocks in its second `open`; killed at 20 s | error at the directive |
| (c) `/dev/zero` | reads without end; killed at 20 s | reads without end; killed at 20 s | error at the directive |
| (d) a named pipe | stops there and blocks; killed at 20 s | stops there and blocks; killed at 20 s | stops there; error |
| (d) `/dev/null` | stops there, the empty file; exit 0 | stops there, the empty file; exit 0 | stops there, the empty file; exit 0 |
| (d) `/dev/zero` | stops there, reads without end; killed at 20 s | stops there, reads without end; killed at 20 s | stops there; error |

Both references end the search at a special file, as this crate does, and
never take the regular file from the later directory: Icarus Verilog
searches by opening each candidate and Verilator by `stat` on it, and both
then read what they opened. Neither reports an error for the file. Verilator
opens each include twice and keeps the second read, so a named pipe needs a
writer for each `open`; given two writers in turn, it output the second
one's text. Where Icarus Verilog reads without end it wrote over 300 MB to
its output file in those 20 seconds; Verilator read `/dev/zero` 64 KB at a
time. IEEE 1800-2017 §22.4 says where the `<file>` form is searched and
nothing about the kind of file an include may name, so the error, which
keeps every include bounded, is this crate's own. To reproduce (d) with a
named pipe, on Linux:

```sh
mkdir -p a b && mkfifo a/kind.vh && printf 'wire from_b;\n' > b/kind.vh
printf '`include "kind.vh"\nmodule m; endmodule\n' > top.v
timeout 20 tools/oracle/iverilog -E -g2012 -o pp.v -I a -I b top.v
timeout 20 tools/oracle/verilator -E --default-language 1800-2017 -Wno-fatal +incdir+a+b top.v
cargo run -p iapyx-preproc -- -I a -I b top.v
```

The two `timeout` lines are killed at 20 seconds. The last exits 1 with
`cannot read .../a/kind.vh: include requires a regular file or the null
device`.

## Fuzzing

[`tools/preproc-fuzz`](../tools/preproc-fuzz/README.md) splices programs
from directive fragments and random bytes and preprocesses them for a
bounded time, checking that nothing panics and that the map stays whole.
[`.github/workflows/fuzz.yml`](../../.github/workflows/fuzz.yml) runs it
for a minute on each CI platform.

## Licence boundary

Written from the IEEE standards and the behaviour of the references run as
external programs; nothing here is copied or translated from another
simulator. The conformance suite is fetched by pinned reference and never
committed; see [`CONTRIBUTING.md`](../../CONTRIBUTING.md).
