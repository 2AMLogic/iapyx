# Typing and constant evaluation

The design note for the first part of elaboration, the module `iapyx::typing`
under [`iapyx/src/typing`](../iapyx/src/typing): the type system, the typing
of an expression and the evaluation of a constant one. Which rules of the
standards are read is in [`typing-coverage.md`](typing-coverage.md); this
note holds the design.

## What elaboration needs from it, first

A parameter's value, a range's bounds, a generate condition, a case
selector, the width of a port: each is a constant expression, and each has
a type before it has a value. The rest of elaboration (hierarchy,
parameters under override, generate blocks, name resolution) consumes three
things from here:

- a [`DataType`](../iapyx/src/typing/data_type.rs): the bits and the
  signedness of an integral type, a real, a string, an aggregate, with the
  members and dimensions that a select reads;
- the self-determined type of any expression, by
  [`Evaluator::type_of`](../iapyx/src/typing/evaluator.rs);
- the value of a constant expression in the type of its target, by
  [`Evaluator::evaluate`](../iapyx/src/typing/evaluator.rs).

## Layers

| Layer | Module | What it does |
|---|---|---|
| Types | `data_type` | The data types of IEEE 1364-2005 clause 3 and IEEE 1800 clauses 6 and 7: vectors with an element, a signing and packed dimensions; the integer atom types; reals; strings; packed and unpacked structs and unions; enums; unpacked arrays with their dimensions. |
| Values | `value` | A constant value: a [`Vec4`](../../iapyx-value/src/vec4.rs) of `iapyx-value` with a signedness, a real, or a string; and the conversion an assignment makes to a target's type. |
| Literals | `literal`, `time` | Number and string literals read from their tokens; time units and the scale of time of a scope. |
| The walk | `evaluator`, `expr`, `operators`, `constructs` | One recursive walk over an expression that gives its type and, when it is constant, its value. |
| Declarations | `declaration` | The type a declaration writes, and the bindings its names make: parameters, specparams, typedefs, variables, a function's return type. |
| Functions | `const_fn`, `system` | A constant function run on constant arguments; the constant system functions. |
| Names | `scope` | The [`Resolver`](../iapyx/src/typing/scope.rs) boundary and a flat table that answers it. |
| Diagnostics | `diagnostics` | The errors of the language and the constructs not read yet, each with the range of its text. |

## The walk

An expression node is evaluated in a *context*: the width and the
signedness the expression around it gives it, or nothing for a
self-determined operand. Each operator computes its own type from its
operands' self-determined types, then evaluates its operands in the
context it gives them (IEEE 1364-2005 §5.4.1, Table 5-22; IEEE 1800-2017
§11.6.1, Table 11-21):

- `+ - * / % & | ^ ~^` and `?:` take the width of the widest operand and
  the context's, and the signedness of all their operands together;
- `~ - +` and the shifts take the context and keep their operand's type;
- the right operand of a shift, the exponent, the condition of `?:`, the
  operands of a comparison, of a logical operator, of a reduction, of a
  concatenation and of `inside` are self-determined;
- a comparison, a reduction and a logical operator give one unsigned bit
  whatever the context.

Three things the differential run settled, and the code follows:

1. **The signedness of the whole expression reaches every operand.** In
   `c + a` with a signed `a` and an unsigned `c`, `a` is converted to
   unsigned, so it is extended with zeros: the context's sign flows down
   with its width. It is determined inside the expression, by its own
   operands: an assignment's target gives its width and takes no part in
   the signedness (IEEE 1364-2005 §5.5.1; IEEE 1800-2017 §11.6.2 and
   §11.6.3). Measured on the pinned pair, a signed 8-bit `-1` assigned to a
   16-bit unsigned target is `16'hffff`.
2. **An operator runs at the width of its evaluation.** The operands are
   taken to that width before the operator runs, whichever gave them their
   own: `~x` in a 12-bit target inverts the 12 bits `x` was extended to.
3. **A type is computed once per operand.** An operator reads each
   operand's self-determined type, then evaluates it once for its value.

The depth of the walk is bounded (200 levels, the parser's own limit of
nested expressions): a longer chain of operators is reported rather than
allowed to overflow the stack. The bound is an [`Options`] field.

[`Options`]: ../iapyx/src/typing/evaluator.rs

## Names

Nothing here resolves a name. A [`Resolver`](../iapyx/src/typing/scope.rs)
answers, for a path of names, what the path names in the scope it stands
for: a type, a value and its type (a parameter's value is a constant, a
variable's is not), or a function. `MapScope` answers from a table of
single names, which the tests use and which a flat scope is: a module's
own parameters in order, a constant function's locals above the scope it
was called in, a package's items. The scope tree of a design (packages,
hierarchy, generate scopes) is name resolution's work and will implement
the same trait.

A constant function is run on a `Resolver` of its own: the arguments and
the locals, above the scope of the call. It may read nothing in another
scope (IEEE 1364-2005 §10.3.5), assign only its own variables and its
name, and it costs a step of a budget per statement and per pass of a
loop, so one that never ends is reported. The values it reads are
evaluated with the same walk as any expression, including nested calls.

## What is not read yet

A construct iapyx does not read is reported as *unsupported*, apart from
the errors of the language, with the range of the construct; the
[coverage table](typing-coverage.md) lists each with a test that proves
it is reported where it is written. Today those are array constants and
assignment patterns, the methods of strings and enums, `type ( ... )` as a
data type, classes, interfaces, tagged unions, randomize, and any name or
type in another scope.

## Tests

- One test per rule, in [`tests/typing.rs`](../iapyx/tests/typing.rs) for
  IEEE 1364-2005 and [`tests/typing_sv.rs`](../iapyx/tests/typing_sv.rs)
  for what IEEE 1800 adds.
- The coverage table, kept honest by
  [`tests/typing_coverage.rs`](../iapyx/tests/typing_coverage.rs).
- The differential test, [`tests/typing_differential.rs`](../iapyx/tests/typing_differential.rs):
  generated constant expressions, each written three times into a module
  (as an untyped parameter, in a 12-bit unsigned and in a 20-bit signed
  assignment context), run through the pinned Icarus Verilog and Verilator
  and compared with this crate: 562 expressions with `x` and `z` against
  Icarus Verilog alone, and 1244 known ones against both, with the IEEE
  1800 constructs Icarus Verilog 13.0 does not read checked against
  Verilator alone. The references are compared with each other too; where
  they disagree, the standard decides and the disagreement is recorded in
  [the coverage table](typing-coverage.md#reference-disagreements).
