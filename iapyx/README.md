# iapyx

This crate provides name resolution, expression typing, constant evaluation
and elaboration for iapyx, a
from-scratch, MIT-licensed Rust simulator for Verilog and SystemVerilog.
The simulation kernel is planned. See <https://github.com/2AMLogic/iapyx>
for the project status.

## What it holds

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
