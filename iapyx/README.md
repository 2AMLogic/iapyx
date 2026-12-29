# iapyx

This crate provides name resolution, expression typing, constant evaluation
and elaboration for iapyx, a from-scratch, MIT-licensed Rust simulator
for Verilog and SystemVerilog.
The simulation kernel is planned. See <https://github.com/2AMLogic/iapyx>
for the project status.

## What it holds

- **`sdf`** reads SDF 3.0 files into typed delay and timing-check tables;
  nothing annotates a design with them yet. See its
  [coverage](../docs/gate-level.md#sdf-reader-coverage).
- **`memfile`** reads the files of `$readmemb` and `$readmemh` into the writes
  they make, and writes the words of a memory as `$writememb` and
  `$writememh` do; nothing executes the tasks yet. See
  [memory files](../docs/memory-files.md).
- **`names`** resolves scopes, package imports and exports, hierarchical
  names, and interfaces and modports over the syntax tree. It records
  resolved references and reports unresolved names with source locations.
- **`typing`** determines expression types and evaluates constants. See
  the [typing rules](../docs/typing.md) and their
  [coverage by language section](../docs/typing-coverage.md).
- **`elab`** reads parsed compilation units directly to resolve the instance
  hierarchy, evaluate parameters and localparams per instance, select
  generate blocks and apply `defparam` overrides. It declares the objects
  in each scope before lowering connections and processes into the
  `design` tables.
- **`design`** stores the elaborated hierarchy, typed objects, processes,
  expressions and statements in indexed tables. The planned kernel can
  consume these tables without parsing the source again. A design location
  resolves to the file, line and column of the original source, through
  `` `include `` directives and macro expansions, with a note per
  expansion for a diagnostic.

```
use iapyx::elab::{elaborate, SourceFile};

let text = "module m(input wire a, output wire y); assign y = ~a; endmodule\n";
let found = elaborate(vec![SourceFile::new("m.v", iapyx_syntax::parse(text))], None);
assert!(!found.has_errors(), "{}", found.render());
assert_eq!(found.design.processes_of(found.design.roots()[0]).count(), 1);
```

Each call can take several parsed files and an optional top module. Use
`SourceFile::with_source` to attach the preprocessor’s source map.

## The command

The `iapyx` command runs the front end over the files of its command line,
read in order as one design: preprocessing, parsing and elaboration. It
prints each diagnostic with its file, line and column and prints nothing
for a design it accepts.

```sh
cargo run -p iapyx -- -I include -D WIDTH=8 --top top src/top.sv src/leaf.sv
```

| Option | Effect |
|---|---|
| `-I DIR`, `--include DIR` | Search `DIR` for `` `include `` files (repeatable). |
| `-D NAME[=VALUE]`, `--define NAME[=VALUE]` | Define a text macro before reading (repeatable). |
| `--top MODULE` | Elaborate from `MODULE`; without it, from every module no other module instantiates. |
| `--verilog` | Read the files as Verilog-2005 instead of IEEE 1800. |
| `--stop-after STAGE` | The last stage to run: `parsing` or `elaboration`, the default. `simulation` is refused, because the kernel is not built. |

The exit status tells the outcomes apart:

| Status | Meaning |
|---|---|
| 0 | No error was reported. |
| 1 | The design is rejected: errors, none of them a construct iapyx does not read yet. |
| 2 | Usage error. |
| 3 | At least one error is a construct iapyx does not read yet, whatever other errors come with it. Such a diagnostic ends with the name of its language section in brackets, as `[classes]`; the sections are the rows of the [elaboration coverage table](../docs/elaboration-coverage.md). A run asked for a stage that is not built exits 3 as well. |

The conformance runner reads status 3 as unsupported, with no pattern over
the messages; see
[the front end's tests](../tools/conformance/README.md#the-front-ends-tests).

## Coverage

The [name resolution coverage table](../docs/name-resolution-coverage.md)
tracks implemented rules and open gaps by language section. The
[elaboration coverage table](../docs/elaboration-coverage.md) tracks
ports, nets and variables, instances and connections, continuous
assignments, Verilog-2005 statements, gates and time scales. An unsupported
construct leaves the elaborated design incomplete and is reported with
its language section and source position. The design tables, elaboration
rules and overlap with capsaicin's netlist layer are described in
[`docs/elaborated-design.md`](../docs/elaborated-design.md).

`cargo test -p iapyx` checks name resolution, typing, elaboration, the coverage
tables and the boundary that keeps the `design` module free of syntax.
Inspect an elaborated design with the `elaborate` example.

```sh
cargo run -p iapyx --example elaborate -- --tree src/top.sv src/leaf.sv
```
