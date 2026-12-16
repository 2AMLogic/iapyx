# iapyx

The elaborated design representation of a Verilog and SystemVerilog
design, and the elaborator that builds it from the syntax tree. Nothing
simulates yet: the kernel that runs a design is planned, and the plan and
status are in the repository: <https://github.com/2AMLogic/iapyx>.

## What it holds

- **`design`: what the kernel reads.** A design owns every part of it in
  tables an index points into: the instance tree, the objects every scope
  declares (nets, variables, parameters, events) with their types, the
  processes, and the expressions and statements as trees of indices. A
  name is an object, a literal is its value, and a design holds no syntax,
  so the kernel runs one without parsing again.
- **`elab`: the elaborator.** It reads the typed view of the syntax tree
  (`iapyx-syntax`) once to list the definitions and twice per instance,
  declaring and then lowering, so a name is known before the process that
  uses it.
- **Where everything came from.** Every part carries a location that
  resolves to the file, line and column of the original source, through
  `` `include `` directives and macro expansions, with a note per
  expansion for a diagnostic.

```
use iapyx::design::SourceUnit;
use iapyx::elab::{elaborate, Options};
use std::sync::Arc;

let text = "module m(input wire a, output wire y); assign y = ~a; endmodule\n";
let unit = SourceUnit::file("m.v", Arc::from(text));
let found = elaborate(&iapyx_syntax::parse(text), unit, &Options::default());
assert!(!found.has_errors(), "{}", found.render());
assert_eq!(found.design.processes_of(found.design.roots()[0]).count(), 1);
```

## What is read, and what is not

Coverage is tracked by language section in
[`docs/elaboration-coverage.md`](../docs/elaboration-coverage.md): the
structural core of the language elaborates (ports, nets and variables,
instances and connections, continuous assignments, the statements of
Verilog-2005, gates, time scales), and a construct elaboration does not
read is reported once, with its section and its position, and leaves the
design incomplete. The representation, the rules elaboration follows, and
what it shares with capsaicin's netlist layer are in
[`docs/elaborated-design.md`](../docs/elaborated-design.md).

Development: `cargo test -p iapyx` runs the elaborator's tests, the
coverage table's and the boundary that keeps the `design` module free of
syntax. To read a design by hand:

```sh
cargo run -p iapyx --example elaborate -- --tree src/top.sv src/leaf.sv
```
