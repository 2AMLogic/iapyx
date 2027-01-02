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
| Types | `data_type` | The data types of IEEE 1364-2005 clause 3 and IEEE 1800 clauses 6 and 7: vectors with an element, a signing and packed dimensions; the integer atom types; reals; strings; packed and unpacked structs and unions; packed arrays with their element types and dimensions; enums; unpacked arrays with their dimensions. |
| Values | `value` | A constant value: a [`Vec4`](../iapyx-value/src/vec4.rs) of `iapyx-value` with a signedness, a real, a string, or an aggregate of these (the elements of an unpacked array, the members of an unpacked struct, the entries of an associative array); and the conversion an assignment makes to a target's type. |
| Literals | `literal`, `time` | Number and string literals read from their tokens; time units and the scale of time of a scope. |
| The walk | `evaluator`, `expr`, `operators`, `constructs` | One recursive walk over an expression that gives its type and, when it is constant, its value; the constructs that are not operators (calls, casts, `inside`, streaming, assignment patterns). |
| Declarations | `declaration` | The type a declaration writes, and the bindings its names make: parameters, specparams, typedefs, variables, a function's return type, and the names of an enum written as the type of any of them. |
| Functions | `const_fn`, `system`, `methods` | A constant function run on constant arguments; the constant system functions; the built-in methods of a string and of an enum value, `size` of a dynamic array or of a queue, the methods that write one, and the methods of an associative array: `num` and `size`, `exists`, `delete` and the four that find a key. |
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

A concatenation with an operand of the string type is a string (IEEE
1800-2017 §6.16, §11.4.12): each operand is converted to a string as an
assignment converts it, and the characters are joined in order; a
replication repeats them, and the characters are bounded as the bits of a
value are. A single index reads a byte from the result, the signed `byte`
that `getc` returns (IEEE 1800-2017 §6.16.3, Table 6-9, §6.11.1), with zero
for an index outside the string. An index of a named string, `S[i]` of a
string parameter or `v[i]` of a string variable, reads the same byte
through the same reading (Table 6-9). The result initializes a string and
compares as a string. An integral target requires an explicit conversion.
A string literal alone is the unsigned constant it
stands for (IEEE 1364-2005 §2.6.1), and a concatenation of those alone is
a vector. With a string operand, `==` and `!=` compare the characters and
return `logic`. The case equalities `===` and `!==` return `bit`
(IEEE 1800-2017 §11.3, Table 11-1). They compare known characters as
plain `case` does. An integral operand containing `x` or `z` never matches
a string. Ordering with `<`, `<=`, `>` and
`>=` takes two strings, or a string and a string literal (IEEE 1800-2017
§6.16, Table 6-9), and returns a two-state `bit`. At the first byte that
differs the smaller byte is less, and a string that is a prefix of the
other is less. Numeric operands require conversion to string before
ordering.

All integral comparisons in an `inside` set share a width and signedness
(IEEE 1800-2017 §11.4.13), including when another member is a string.
The selector must be singular. An unpacked array on the right contributes
its elements recursively. For an associative array, each stored value is
an element, so an empty array contributes no matches. A `case ... inside`
item uses the same comparison (§12.5.4).
Each integral singleton is the right operand of wildcard equality, and a
range includes both endpoints. A `$` endpoint leaves that end unbounded.
For example, `x inside {[$:hi]}` tests `x <= hi`. At most one end of a
range may be `$`; `[$:$]` is an error. This also applies inside a queue index, where the range's
open endpoint is independent of the queue length.
Comparisons with a string use the character equality and ordering rules above, with the selector evaluated at its own
width and signedness. A mixed set shares the selector's self-determined
reads across both contexts, including the result of a constant function
call. An invalid bound is diagnosed where it appears.
The operand and the members are read as elements, nodes or string-literal
tokens, since the parser wraps a literal operand in no node. `$bits` of a
value of the string type reads the value, 8 for each of its characters
(§20.6); the type alone has no size. `$typename` returns the resolved
type's name as a string (§20.6.1). Its operand can be a data type or an
expression, including a variable whose value is known only at run time.
In a process call, a written type must also have an elaborated design
representation. For example, a parameter can query an inline struct, while
a process call with that type reports the unsupported operand
(see [elaboration coverage](elaboration-coverage.md)).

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

## Aggregates

A constant of an unpacked array type is a `Value::Array` of its elements, in
the order of the outermost range from its left bound on; an element that
has a range of its own is an array of its own. A constant of an unpacked
struct type is a `Value::Struct` of its members, in the order of the
declaration. A packed struct or union is an integral value as before. A
constant of a dynamic array or a queue type is a `Value::Array` of the
elements it holds, none until a pattern or an assignment gives it some
(IEEE 1800-2017 §7.5.1, §7.10.1). A constant of an associative array type is
a `Value::Assoc` of the entries a write gives it by key, each the key in the
index type and its element, and none until then (§7.8).

`==` and `!=` compare two values of one unpacked type (§11.4.6), through
`logical_equality` in [`operators.rs`](../iapyx/src/typing/operators.rs),
which the arms of a conditional under an ambiguous condition share
(§11.4.11). The operands shall be of equivalent types (§6.22.2), as the
unpacked arms of a conditional shall be. Each pair of elements or members
compares under `==` and the results combine: a pair that differs makes the
whole differ, and otherwise a pair that is ambiguous makes the whole
ambiguous, so an `x` or a `z` bit is not equal to itself; two variable-size
arrays of different lengths differ, and two associative arrays agree when
each key of one names an entry of the other whose element agrees. The bit is
`bit` when each operand is of a two-state type in every part, and `logic`
otherwise. `===` and `!==` compare the same operands, each bit of a part, an
`x` or a `z` included, matching the same bit alone (§11.4.5). The relational
and wildcard operators take no unpacked operand.

An assignment pattern can name its own type (IEEE 1800-2017 §10.9).
For example, `localparam P = pair_t'{1, 2};` constructs a `pair_t` and
gives `P` that type. An integer atom such as `byte` or a type reference
such as `type(row)` can also supply the type. An enclosing assignment or
call converts the resulting value after the pattern's entries are read.

A pattern without a type prefix takes its type from its target.
[`Evaluator::evaluate`] and [`Evaluator::check_assignment`] use the
initializer's destination type. For a function or method argument,
`Evaluator::argument_typed` uses the formal's type. The formal also supplies
the type for a pattern in a default argument. The target reaches a pattern
in parentheses, in a branch of a conditional and in a corner of a
`min:typ:max` too (§10.8): `localparam int A[2] = W ? '{1, 2} : '{3, 4};`
reads each pattern as an `int` array of two. `Evaluator::give_pattern_type`
records the type for the reading that gave it, and the walk reads the
pattern in it where it meets it. A pattern that no such context reaches has
no type (§10.9): `B == '{1, 2}`, `$bits('{1, 2})` and the value of a
parameter written without a type are errors at the pattern, which the type
written before it, `T'{1, 2}`, makes good. A positional
pattern gives a fixed-size unpacked array or an unpacked struct one value
per element or member, with a replication `N { value, ... }` giving the
values of its list `N` times over where it is written. A packed struct
takes the same patterns for its members, and a packed array, a vector and an
integer atom type one value for each element of the first packed dimension
or each bit of the atom, the parts assembled into one packed value. A keyed
pattern gives a fixed-size unpacked array
the value of each `index: value` entry to the element its index names in
the declared range, and the value of a `default` entry to every element no
entry names. For a dynamic array or queue, a positional pattern supplies
one element per value. An indexed pattern extends from zero through its
greatest explicit index. A `default` fills any gaps. For example,
`'{2: 7, default: 4}` gives three elements in order, 4, 4 and 7.
A default alone gives an empty array. A bounded queue keeps the prefix
that fits its bound (§10.9.1, §7.10.3). For an associative
array a keyed pattern gives each `key: value` entry's key an entry, in the
order the entries are written, the key a constant read as an index is
(§7.8) and the value in the element type, and the empty pattern no entry;
a `default: value` entry gives no key an entry, and its value is what a
read of a key without an entry takes. A type key in a variable-size array
pattern is an error.
The declared element type applies to every entry, including
an unused `default`. The evaluator reads the default's value only when it
needs to fill an element. Each value takes the conversion of an assignment
(§10.8). A fixed-size array index must be a known constant within the
declared range. A dynamic array or queue index must be a known nonnegative
integer constant. An
invalid index is diagnosed at its key, a repeated index at the second key,
and a repeated `default` at the second `default` entry. A positional
pattern with the wrong number of values or a keyed pattern with a missing
element is diagnosed at the whole pattern. The count of a replication is a
constant, known, nonnegative integer, read before any value as the count of
a replicated concatenation is (§11.4.12), and a count of zero gives no value
where another entry gives one. A value of its list is read once for each
type its copies give a value to, and each copy is charged. A pattern for a
value that is neither an array nor a structure, a `real`, a `string`, an
enum, a scalar or a union, is an error at the pattern (§10.9). A pattern
for a value of a type another scope names is reported as unsupported at
the pattern.

In a keyed pattern for an unpacked struct, an explicit member name wins.
Each remaining member takes the value of the last matching type key, or
the `default` when there is no match (IEEE 1800-2017 §10.9.2). A bare name
that could name both a member and a typedef selects the member. An unknown
name and a second explicit entry for the same member are diagnosed at the key.

The value of an entry may be a pattern of its own (IEEE 1800-2017 §10.9.2).
It has the type of the element or member the entry gives a value to, and
gives it a value part by part, positionally or by key: a row of a
multidimensional array, a struct that is an element of an array or a member
of a struct. A `default` that is a pattern fills each element or member no
other entry names, as a whole, as a default of exactly that type does. A
wrong count, a wrong index or a missing value of a nested pattern is
diagnosed as it is at the top of an initializer, inside the nested pattern.
Each pattern of its own is one level of the depth bound above, and the
parser's own limit on nested expressions keeps a pattern it reads well
within the default one.

Type matching follows §6.22.1. For example, `int` matches
`bit signed [31:0]`, while `bit signed [0:31]` has different bounds.
`real` and `realtime` match. A typedef preserves the identity of a struct
or enum, and each separate declaration defines a distinct type. Use a
typedef to key a signed or dimensioned type, such as
`typedef logic [3:0] nibble_t;` followed by `'{nibble_t: 5, default: 0}`.
The evaluator also accepts the bare `string` key used in the §10.9.2 example.

A type reference, `type(expression)` in a declaration or a cast, takes the
self-determined type of its operand without reading a value (§6.23). Two
type references are compared by `==` and `!=`, or by `===` and `!==`, with
the matching above: one `bit`, for `==` and `===` `1` when the two types
match and `0` otherwise. A generate `case` and the `case` of a constant
function whose selector and items are all type references take the first
item whose type matches. A type reference is an operand of those four
operators and an expression of such a `case` alone, beside other type
references; anywhere else in an expression it is an error.

Each selected value is evaluated in its destination type. Members of a
matching type share the result, and an unused entry is skipped. A default
of a matching aggregate type initializes the whole member. Where no type
key matches an element or member of aggregate type as a whole and the
`default` is not of its type, matching continues recursively through
structures and fixed-size arrays (§10.9.1, §10.9.2). Each part takes the
last matching type key, else the `default`. The parts of a packed value
are assembled into one value. For
`typedef struct { int x; byte y; } inner_t;` and
`'{int: 7, default: 0}` applied to a struct with an `inner_t` member, the
member is `(7, 0)`.

A queue that takes a shared entry keeps what fits its own bound, although the
entry is read once for the types that differ only in queue bounds (§7.10.3).
A dynamic array or a queue reached this way holds no element, and the empty
ones a value holds are limited in number. Reaching into
an associative array is reported as unsupported;
`'{default: '{default: 3}}` gives each array of `int a[2][string]` its
`default`. [Assignment pattern coverage](typing-coverage.md#associative-arrays)

An index of an array constant picks the element at the position the index
has in the declared range. For a dynamic array or a queue the index counts
from 0, an index past the elements it holds gives the same default value
of the element type (§7.5.1, §7.10.1), and a write through it in a constant
function stores nothing, except at the next queue index of a queue with room,
which appends an element, also through a select of its bits (§7.10.2).

An index of an associative array is a key (§7.8). `Evaluator::assoc_key` in
[`expr.rs`](../iapyx/src/typing/expr.rs) reads it where the select is: in
the index type of a declared one, as an assignment converts it, and on its
own for the wildcard `*`, where it shall be integral. A key that is not
known after the conversion names no entry: a read takes the default value of
the element type and a write gives none a value. `Value::key_names` in
[`value.rs`](../iapyx/src/typing/value.rs) decides which entry a key names:
equality in a declared index type, and for the wildcard `*` equality of
the unsigned bit patterns after zero extension (§7.8.1). For example,
`8'shff` and `8'hff` name the same entry, while `32'shffffffff` names
a separate entry. A read adds no entry, so `num` counts the keys
written. Reading a missing entry constructs its whole default element. If
that element exceeds the constant width limit, the evaluator reports the
limit at the select and stops evaluating the constant.

On the left-hand side of an assignment a key is a `Part::Key` of the
target. For a whole-entry assignment, `Frame::store` inserts or replaces
the assigned value directly. A partial write or an array method on a new
entry starts from the array's default, or the element type's default when
the array has none (§7.8.7). The width limit applies to the key and the
completed entry. Compound assignments and `++` read the element first
through `Frame::selected_value`. `num` and `exists` give an `int`. If evaluating the key of `exists` changes the array, the
lookup reads its current entries using the receiver selectors already
evaluated. A constant function calls `delete` as a
statement or as `void'( ... )`, with its parentheses or, for every entry,
without them, and `Frame::delete_entries` removes the
entry its key names or every entry and gives their bits back. An
assignment pattern gives the array its entries: `Evaluator::assoc_pattern`
in [`constructs.rs`](../iapyx/src/typing/constructs.rs) reads each `key:
value` entry through `assoc_key`, as a constant key, and charges it as a
write by key charges an entry. The value of a `default: value` entry is
kept beside the entries, in `Value::Assoc`: `Value::entry_or_default`
gives a read of a key without an entry that value, `Frame::insert_default_entry`
starts the entry of a write that reads the element first from it, a copy
of the array takes it, and no method counts it.

The methods that find a key, `first`, `last`, `next` and `prev`, and a
`foreach` over the array take the keys in the order of the index type (IEEE
1800-2017 §7.8, §12.7.3): `key_before`, `sorted_keys` and `iterated_key` in
[`methods.rs`](../iapyx/src/typing/methods.rs) order two strings by their
characters and two integral values by their size with the signedness of
the index type, and find the smallest key, the largest, the smallest one
greater than a value and the largest one smaller than it. `Frame::iterator_operand`
in [`const_fn.rs`](../iapyx/src/typing/const_fn.rs) writes the key into the
variable that is the argument of the call, as an assignment writes the
left-hand side, and the call gives whether one was found; the argument is
read in the index type first, as the argument of `exists` is.
`Frame::foreach_keys` binds a loop variable of the index type to each key
the array holds when the loop starts, in that order. The same loop runs in
a dimension after the first the loop variables name: `Frame::foreach_selected`
gives the element the loop variables before it select when that loop
starts, and the keys are read from it then, in that order. An argument of
an integral type smaller than the index type takes the key truncated to
fit it, and the call gives -1 in place of 1 (§7.9.8): `narrower_than_index`
compares the two widths. An array with the wildcard index type shall not be
used in a `foreach` or with a method that gives an index (§7.8.1), its keys
having no one type: `Evaluator::method_call` reports the four methods at
the method name, before their arguments are read, and
`Frame::foreach_header` the loop at the loop variable of the dimension, in
the first dimension or in a later one, each an error of the language.
`size` of an associative array gives what `num` gives (§7.9.1).

The methods that write a dynamic array or a queue are read in a constant
function alone, where there is a variable to write (§7.10.2; the `delete`
of a dynamic array, §7.5). `Frame::array_call` in
[`const_fn.rs`](../iapyx/src/typing/const_fn.rs) reads one: the path before
the method's name names the array, a variable of the function, a member or
an element of one, and the arguments are read as those of any method are,
the item in the element's type. `array_written` in
[`methods.rs`](../iapyx/src/typing/methods.rs) gives the elements the
method makes the array hold and the element a pop removes, and
`Frame::write_array` stores them in place and charges what they add to the
width of the constant, as an appended element is charged. `push_back`,
`push_front`, `insert` and `delete` give no value, so a constant function
calls them as statements. A pop gives the element it removes, and is read
where the pop is the whole of what the function reads for a value: an
assignment's right-hand side, plain or compound, an initializer, the value
of a `return` and a condition, and where the pop is an operand of a
larger expression. There `Frame::pop_operand` is asked for before the
value the method is called on is read (`Evaluator::pops`, which the frame
sets while it reads its body), so the receiver is resolved once, against
the queue without the element, and the operands after it read the queue
without it too: `q.pop_back() + q.size()` gives the element and a size
one less. When an index or slice bound pops from its own receiver, the
select uses the updated queue. This also applies to a queue in a struct
member or an array element. Earlier indices are evaluated once. With
`q = '{1, 3, 7}`, the slice `q[q.pop_front():$]` gives `'{7}`.
A string-width query such as `$bits(a[1].pop_front())` reads the selected
string and preserves the queue when `a` is a const local. Of a queue that is
not `const`, `$bits` reads the pop for its type and its value only where the
width depends on it: a queue of strings loses the element, as Verilator 5.054
reads it at run time, and a queue of `int` keeps it, the width of `int`
coming from its type.
`delete`, `pop_front` and `pop_back` take no argument they require, so each
is also written without its parentheses (Annex A.8.2): `q.delete;`,
`q.pop_front;` and `x = q.pop_front + 1`. The path is then the call with no
argument. As a statement `Frame::bare_array_write` reads it, through
`Frame::array_call`, and where a value is read `Evaluator::path` asks
`Evaluator::bare_array_write` in
[`methods.rs`](../iapyx/src/typing/methods.rs) before it reads the path,
which reaches `Frame::pop_operand` as the call does. The type of what
precedes the name tells the method from a member of a struct of the same
name (`Frame::bare_written`), and `Frame::bare_write_target` refuses an
array that is not the function's to write, a `const` variable or a constant
of the scope, where the statement runs and where it does not; the operand
of a type query is not checked. `push_back`, `push_front` and `insert`
require arguments, and are errors at the method name without their
parentheses (`Evaluator::no_arguments`). Icarus Verilog 13.0 and Verilator
5.054 read the spellings without parentheses at run time, and part on which
of two pops in one expression comes first: this crate reads the left one
first, as Icarus Verilog does.
A method that gives a value and needs no argument is written without its
parentheses as a statement of a constant function too (Annex A.8.2; §13.4):
`s.len;`, `e.next;`, `q.size;` and `void'(s.len);`. `Frame::value_method_statement`
reads the path as the expression it stands in is and does without the value,
on a variable of the function, an argument, a member or an element of one, a
`const` variable and a constant of the scope; a method that writes an array
is read before it. A path that is one name alone, `s;`, is a call by its
name of what is no task or function, and is refused at the name where the
name is a variable, an argument or a constant (`Frame::name_alone`), in a
statement that runs and in one that does not, as Verilator 5.054 refuses it
at compile time. Before, the first was refused as a call of the name the
path starts with, and the second only where the statement ran.
The reduction methods of an unpacked array (IEEE 1800-2017 §7.12.3) are in
[`reductions.rs`](../iapyx/src/typing/reductions.rs). `Evaluator::reduce`
folds the elements from the first on with the binary operator the method is
named after, in the type of the element or of the `with` clause. The
iterator is a name above the scope of the call (`LocalNames` in
[`scope.rs`](../iapyx/src/typing/scope.rs)), so each pass that reads names
skips the argument that declares it and the clause
(`reductions::children_in_scope`) and reads the clause with the iterator
declared. The iterator holds a copy of its element (`IteratorElement`), so
a pop or a key iterator written in the clause of a constant function
writes the copy and not the array: `Frame::through_iterator` holds the copy
as a variable of the function for as long as the method writes it, which
is how a pop and a key reach any other variable, and gives the iterator
back what the method made of it (§7.12).
Before a constant function runs, its declaration pass checks method names
and argument counts in `Frame::check_method_arguments`. It types the
receiver without reading arguments and skips the operand of a type query.
It checks a standalone path as a subroutine call, so both `s.bogus;` and
`if (0) s.bogus;` report an error at `bogus`. This check applies to strings,
enums, arrays, structs and constants in scope. A call of any name on a type
`has_no_methods` names (an integral type that is no enum, a real, a struct or
union, a chandle) is the same error. In method calls, member
expressions and standalone paths the same diagnostic wording comes from
`no_such_method` in [`methods.rs`](../iapyx/src/typing/methods.rs). For example,
`` `bogus` is not a method of a value of type `string` ``. Name resolution
reports invalid names before the declaration pass, which reports other
receiver errors once. Unsupported methods are diagnosed when their
statements are typed.
Verilator 5.054 rejects a wrong argument count or an unknown method in an
untaken branch. Icarus Verilog 13.0 accepts these forms in an untaken branch.
A method is called on the value of an expression too, as a `primary` ends
in a member, a method call or a select after a call, a parenthesized
expression or a cast (IEEE 1800-2017 Annex A.8.1; §6.24):
`s.substr(0, 1).len()`, `(s).len()`, `e_t'(2).name()`, `ek(0).next()` for a
function that gives an enum value, `(T).b[1]` for a struct constant and
`s.substr(0, 1)[0]`. `Evaluator::member_of_value` and
`Evaluator::select_of_value` read what stands before the `.` or the `[` on
its own. Enum `first`, `last` and `num` need only the receiver's type.
A key iterator can write during evaluation of a selector or method
argument, so a grouped variable is read again through its resolved
selectors. Methods that write the receiver require a directly named path:
on such a value a method that writes its string is reported as not read
where no value is read, as a statement of its own or under `void'`, and
gives no value where one is read, as on a path.
The declaration pass checks the receiver and method arguments in untaken
statements, including nested calls. A standalone statement, a `void'` cast
used as a statement and a standalone `for` step require a callable member.
Verilator 5.054 reads the forms at run time and refuses a string cast, a
literal, a concatenation and a system function call as the receiver, and
a select after a parenthesized expression. Icarus Verilog 13.0 rejects the
string method chain.
A branch of a conditional that is not taken pops nothing. Under an
ambiguous condition both arms are read, as the arms of a real or a string
conditional are, and arms of an unpacked type give their common value when
they agree. Two arrays of one length that differ are combined element by
element, an element that differs taking the default of its type, and any
other arms that differ give the default of the type (§11.4.11, Table 7-1).
`Frame::refit` checks the evaluated index
of an assignment against the length of the queue after the pop, also
after a pop written inside the right-hand side of a compound assignment:
a write
at the index equal to the new length appends if there is room, and a write
at a larger index is dropped. A bounded queue keeps its first elements after an
insertion (§7.10.3). An index that is negative or past the end changes
nothing. A pop of a queue that holds no element gives the default value of
the element type: the standard says nothing of it, and Verilator 5.054
reads 0 for a four-state element. The index `$` names the last element of a
queue (§7.10.1), in a bound of a slice too. It may be an operand there, as
in `q[$-1]` and `q[1:$-1]`: `Evaluator::selection` sets what it stands for,
the length less one, while it reads the selects of that queue, so a nested
select counts from its own. Where the queue's length changes before the
element is used, the count is reported as unsupported
(`Frame::check_counted`). `q[lo:hi]` gives a queue of the
same type with the elements at the indices from `lo` to `hi`, a range that
reaches past the first or the last element the elements the queue holds
there, and a range that names none a queue that holds none. The bounds are
read in order as constant integers, and the slice is a value of its own,
which an assignment gives to a queue, to a bounded queue or to a dynamic
array. On the left-hand side of an assignment a slice gives the elements
at the indices from its low to its high bound, `$` in a bound being the
last element when the write happens, those of a right-hand side of as many
elements. The source length is preserved even for a bounded destination
queue, the queue keeps its size, and the width limit is checked against
the completed slice write (`Frame::write_slice` in
[`const_fn.rs`](../iapyx/src/typing/const_fn.rs)); a slice that reaches
past the elements the queue holds, whose bounds are reversed or that takes
a right-hand side of another number of elements is reported as unsupported
at the slice. The [coverage table](typing-coverage.md#dynamic-arrays-and-queues)
records the results for these cases on Verilator 5.054. `size` gives the
number of elements a dynamic array or a queue holds (§7.5.3, §7.10.2),
and a `foreach` runs over them, in the first dimension the loop variables
name and in a later one alike:
`Frame::foreach_elements` in
[`const_fn.rs`](../iapyx/src/typing/const_fn.rs) counts the elements of a
dynamic array or a queue in a later dimension each time the loop over it
starts, at the element the loop variables before it select, and keeps that
bound while the loop runs (§12.7.3). A fixed-size dimension maps its declared
index to its position from the left bound before selecting that element,
through a dynamic, a queue or an associative dimension alike
(`Frame::foreach_selected`).
The array query functions read the outermost dimension of either as
`[0:size-1]` (§20.7). `Evaluator::array_query` in
[`system.rs`](../iapyx/src/typing/system.rs) reads the argument's value for
`$size`, `$right` and `$high` where the result depends on the current length.
`$size` gives the number of elements, `$right` and `$high` the index of the last
element (-1 when empty), `$left` and `$low` give 0, and `$increment` gives -1
at every length. The counts, fixed dimensions and other type-determined
results need only the argument's type. A legal runtime `$size` query of a
dynamic array or queue expression is typed `int` without a value and reports
an error if a constant value is required but unavailable. All eight array
queries reject a type identifier or `type(...)` reference for an array with
a variable-sized dimension, even when the requested dimension is fixed. For
a queue declared as `int q[$]`, `$dimensions(q)` gives 2 and
`$size(q, 2)` gives 32. Selecting a nested dynamic array or queue dimension
of an expression is an error (§20.7–20.7.1). A
member of a struct constant is the value stored for it. An index outside the range, or one with an `x` or a `z`,
gives the default value of the element type (§11.5.1, Table 6-7), the same
value a local of that type starts with in a constant function. An
aggregate is bounded as a vector is: its values together may hold at most
2^20 bits. An assignment pattern for a fixed unpacked numeric parameter
array uses the elaborator's bound of 100,000 elements across all unpacked
dimensions. Each numeric element may hold up to 2^20 bits. For example,
a table of 65,536 32-bit words can be initialized by a pattern, including
in a named instance override. A keyed pattern counts the string bytes in each element before
copying a default into the array, and in each member before copying a
default into the struct. An element or member assignment in a constant
function checks the size of the resulting array or struct, including
strings in nested rows, structs and members.

When the type has no fixed storage width, the evaluator also allows at most
2^20 values below the root of an aggregate. Each nested container counts,
including an empty queue. A tagged union contributes only its active payload
in addition to the union itself. A `void` tag takes no payload slot. A
bounded queue counts the elements it keeps after an insertion.

A declared type is bounded as a value is. The bits of a type's element
times every packed dimension written around it, a named type repeated by a
dimension, and the members of a packed struct together may hold at most
2^20 bits; the bits are counted exactly, so a range spanning 2^32 values
or more is reported and never narrowed. A wider one is reported where it
is declared and no type of it is built, so no value of it is allocated.

## Names

Nothing here resolves a name. A [`Resolver`](../iapyx/src/typing/scope.rs)
answers, for a path of names, what the path names in the scope it stands
for: a type, a value and its type (a parameter's value is a constant, a
variable's is not), or a function. `MapScope` answers from a table of
single names, which the tests use and which a flat scope is: a module's
own parameters in order or a package's items. Elaboration answers it for a
scope of the instance tree during hierarchy construction and declaration
lowering. It resolves names from the nearest scope and provides each
instance's parameter values and module time scale. The rest of the scope tree of a design, its
packages and its named blocks, is name resolution's work and will
implement the same trait.

The names of an enum are constants of the enum's type in the scope where
the enum is declared (IEEE 1800-2017 §6.19), as a typedef's are.
`declares_enum` in [`declaration.rs`](../iapyx/src/typing/declaration.rs)
finds an enum written as the type of a declaration, a typedef, a variable,
a net, a port of a module's header, a parameter or a function's return type,
and `bind_enum_names` binds
its names there before the declaration's own initializer is read; each
declaration is a type of its own, and the declared name has the type of its
names. In a constant function a local, a `const` local and a local parameter
bind them after the declaration and in the block that holds them. An enum
among the members of a struct binds nothing.

The ports a module's ANSI header declares are the scope's too (IEEE
1364-2005 §12.3.3; IEEE 1800-2017 §23.2.2.2, §23.2.2.3). `MapScope::add_ports`
in [`declaration.rs`](../iapyx/src/typing/declaration.rs) declares each by
its name with the type it writes before its names and the dimensions after
them. A port is a variable when its kind is explicitly `var`, its direction
is `ref`, or it is an output with an explicit data type and no net kind.
`input reg a` uses the default input net kind because `reg` names a data
type. `input var logic a` declares a variable. `output logic q` and
`output event ev` declare variables, and `output [7:0] q` declares a net.
In `output logic [7:0] a, wire b, c`, the written `wire` starts a scalar
net declaration and `c` inherits it. A visible typedef can supply the data
type when direction is inherited, as in `output logic a, word_t b`.
Input defaults must be constant expressions and assignment-compatible
with the port type (IEEE 1800-2017 §23.2.2.4). Verilog-2005 output
variable initializers require constant expressions (IEEE 1364-2005 A.2.1.2). SystemVerilog
output variable initializers can read signals. An `inout` or `ref`
port cannot have a default. A first net port with no direction defaults to
`inout`. Header ranges and input defaults can call constant functions
declared in the module body. Each callee reads the module constants visible
at its declaration. A port that shares a name with a later function
keeps its binding, and the function declaration receives the diagnostic.
The type of a port then answers `$bits` and the array query functions where
a constant expression is read; its value is not a constant's to read. A
`.name` port binds nothing. An interface port is reported as unsupported,
and it and its bare continuations are bound to the error type.

The parameters of the header's `#( ... )` list are read before its ports
(IEEE 1364-2005 §12.2.1, §3.11; IEEE 1800-2017 §A.1.3.1, §6.20.2,
§6.20.3), by `read_parameters`, which the same `MapScope::add_ports` calls
first. Each is bound as the body binds a parameter declaration, through
`add_parameters` and `bind_parameters`: by its name, with the type it
writes and its default value, a type parameter as a type. An element of the
list that writes `parameter` or `localparam` or a full data type starts a
new type declaration; a name alone inherits the preceding type. The
keyword remains in effect until the next explicit `parameter` or
`localparam`, even across a change of data type. A signing or packed
dimension without a base type requires an explicit parameter keyword. Thus
`#(parameter int W = 8, N = W + 1)` makes `N` an `int` too. A default reads
the parameters before it, and can call a constant function of the body as a
port's range can. The ports and the items of the body then read every
parameter. An inline enum used as a type parameter's default binds its names
in the module's scope (§6.19). Header defaults use the module's time unit and
precision (§3.14.2, §5.8), including on retries. An overridable parameter
with no default has the type it writes and no value. Unpacked dimensions
give an otherwise untyped parameter an implicit logic element type even
without a default. A value parameter with no written type, unpacked
dimensions or default, `#(parameter U)`, has neither a type nor a value
until an instance overrides it (§6.20.1): its name is the scope's, bound to
the error type, and each read of it, of its value as of its type, reports
at the name that an instance gives it both. The elaborator gives it the type
and the value of the override, and reports the instance that gives it none.
A localparam with no default reports an error at its name (§6.20.1). A value parameter requires a constant
expression as its default, and a type parameter requires a data type
(§6.20.2, §6.20.3). A type parameter takes no unpacked dimensions after
its name (§A.2.4): one is reported where it is written, in a header, in a
body and in a constant function, and the name is bound to the error type.
Read as Verilog-2005, the first element of the list requires `parameter`
(IEEE 1364-2005 §12.2.1): a list that starts with a name is reported at
that name, and its names are still bound. The port declarations of a module
with a non-ANSI header, which a net or a variable declaration of the body
completes, are still not read by a flat scope: name resolution's scope tree
reads those.

A name is declared once in a scope. `MapScope::add_item` reports a second
declaration of a name at the second declaration and keeps the first
binding, through `declared_twice` in [`scope.rs`](../iapyx/src/typing/scope.rs);
`function_body` in
[`const_fn/validate.rs`](../iapyx/src/typing/const_fn/validate.rs) does the
same for the arguments and the declarations of a constant function, when the
function is first read. A named block declares its label in the enclosing
scope and its locals in the block. A local can use the function's name.
Each formal is a declaration, including a formal named after the function.
A non-ANSI input with an implicit data type can take its type from a
separate variable declaration (IEEE 1364-2005 §10.3.1). Any written packed
bounds must agree. Ports in a comma list inherit the preceding base type,
and a port declared in the header is complete.

A constant function is run on a `Resolver` of its own: the arguments and
the locals, above the scope where the function was declared. The
arguments are evaluated where the call is written. The body cannot read
hierarchical names (IEEE 1364-2005 §10.3.5), assigns only its own variables
and its name (a whole array of theirs or an element of one at the index the
declared range names, a whole struct or a member of one, a member of a
packed struct as a part select of its bits), and costs a step of a budget
per statement and per pass of a loop, so one that never ends is reported.
The values it reads are evaluated with the same walk as any expression,
including nested calls. The condition of an `if`, of a `while`, of a `do`
or of a `for` is read once, for its type and its value together
(`Evaluator::evaluate_whole`), so an error in it is reported once.
An index outside the declared range, or one with an `x` or a `z`, gives no
element a value (IEEE 1800-2017 §11.5.1).
A concatenation on the left-hand side of an assignment gives the value out
among its operands (IEEE 1364-2005 §9.2, Annex A.8.5; IEEE 1800-2017
§10.4.1, §11.4.12). `Frame::assign_concat`, in
`iapyx/src/typing/const_fn/concat_target.rs`, resolves each operand as the
left-hand side of an assignment is resolved, a nested concatenation giving
its own operands, and reads the right-hand side once in the type of an
unsigned vector as wide as the sum of their widths, so `{c, s} = a + b`
keeps the carry. The first operand takes the most significant bits, each
converted to the type of its operand as an assignment to it alone converts
them, and the operands are written in source order. An assignment operator,
`++` and `--` read the operands as that one vector first. An operand that
names no variable is an error at the operand wherever the statement stands
(`concat_target_operands`, which the pass over a body that does not run
calls too), and so is one that selects what is no part of its variable or
is of a type that is not integral, which the declared types tell without
reading an index (`Evaluator::check_concat_operand`), in either language.
A streaming concatenation there (§11.4.14.3) is not read and is reported as
unsupported, and so is an assignment pattern after its type among the
operands (§10.9).
A `foreach` gives each loop variable, in nested loops, the indices of one
dimension of an array the function names, from the left bound of its range
to its right bound (§12.7.3): the unpacked dimensions first, then the packed
dimensions of the element, an integer atom type having the implicit range of
its width (§6.3.2). A loop variable is an `int` of its loop alone, or of
the index type of an associative array, and its value at the end of a pass
gives the next index. An empty loop variable skips
its dimension, and a header that names none runs the body not at all.
All loop variables are in scope, with their declared index types and initial
values, when the receiver is first read. A subscript of the receiver can
refer to one of them. A loop variable that hides the name of the receiver
is an error at that variable. The header's named dimensions and unsupported
nested forms are checked from the declared array type, including in untaken
statements and calls.
Repeated calls in one evaluation reuse the checks for foreach headers and call
arguments, along with local parameters of the same function declaration.
Constant functions run during these declaration checks share a second statement
budget of the same size as the execution budget.
A constant function returns a string, an unpacked struct or an array of any
kind as it returns an integral or a real value (IEEE 1800-2017 §13.4,
§13.4.1; §6.16, §6.8, §7.4 to §7.10): the type before the function's name is
its return type, read through a typedef or written inline, and the variable
of its name has that type in the body. `return expression;` converts the
expression to the return type as an assignment does, and a value of another
type is reported at the expression; a function that ends without a `return`
or an assignment to its name gives the default value of the return type.
The call gives a value of the return type wherever an expression is read: a
member, an element, a method or a select after it reads that value as it
reads a constant's, and it is passed whole to a formal of its type. A
method that writes what it is called on has no variable to write on such a
value and is reported as on the value of any expression.
`new [ size ]` gives a dynamic array of the function as many elements as
its size names, each the default value of its type, the elements of the
array the value in parentheses names, which shall be one array the
target takes (IEEE 1800-2017 §7.5.1); the size is a constant, known, nonnegative integer. `$` selects
the last element of a queue, on either side of an assignment (§7.10.1).
A `case`, a `casez` and a `casex` compare the selector with the expressions
of the arms in order and run the first arm that matches (IEEE 1800-2017
§12.5). `CaseComparison`, in `iapyx/src/typing/case.rs`, holds the rule, for
a constant function and for the generate construct alike (§27.5). It is made
from the types of all the expressions, gives the context each is read in and
decides whether two values match:

- integral expressions are read at the width of the longest, and as unsigned
  when one is unsigned;
- with a real among them all compare as reals, each integral expression read
  on its own;
- with a string among them each is read on its own. A string and an integral
  value compare by their characters (§6.16), and two integral values by
  their bits as unsigned values. An `x` or a `z` bit equals no bit of a
  string, and `casez` and `casex` pass over the bits that are do-not-cares
  to them (§12.5.1).

A real beside a string and an unpacked array compare with nothing, and are
reported before any arm is chosen.

A pattern-matching case in a constant function (§12.6.1) evaluates its
selector once. Integral constant patterns compare as the items of a `case`,
`casez` or `casex` do (§12.5): the selector and the constant patterns are
read at the width of the longest, and as unsigned when one is unsigned. A wildcard (`.*`)
accepts any value. A variable pattern (`.v`) also accepts any value and
binds a local copy of the selector, in its own type, for the guard and statement of that arm.
A structure pattern matches a struct member by member, by position or by
member name, and binds the variables inside it; a constant inside it compares
with its member alone. A false or unknown `&&&` guard continues the search. With no eligible arm,
the default runs if present.

The condition of an `if` in a constant function may hold `matches` terms
joined by `&&&` (§12.6.2), with the same patterns. The terms are read in order
up to the first that does not hold. A pattern's variables are read by the
terms after it and by the first branch, not by the `else` branch.

The predicate of a conditional operator takes the same terms (§12.6.3), in any
constant expression. A pattern's variables are read by the later terms and the
first branch. An ambiguous predicate combines the branches (§11.4.11).

A statement that calls a method of a string that writes it, `s.putc(i, c);`
or `void'(s.itoa(n));` (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15),
gives the string it names, a variable of the function, an argument it
received, or an element or a member of one, the text the method writes.
Such a method gives no value: read where a value is needed, it is an
error, and its type is `void`, as the cast `void'(expression)` is. On the
value of an expression, which no variable holds, it is not read where no
value is, `s.substr(0, 1).putc(0, "z");` and `void'(s.substr(0, 1).putc(0,
"z"));` being reported as not read at the method.
In SystemVerilog a constant function can call a function as a statement, written
`f(x);`, `void'(f(x));` or `f;` (IEEE 1800-2017 §13.4, A.6.10):
`Frame::call_statement` runs it as a call read for a value runs and does
without the value it gives. A function declared `void` is called this way
alone; a task and a system task are not called from a constant function.
A constant system function is a statement too, `$clog2(x);` or
`void'($clog2(x));`, and a cast to `void` of what is no call is an error.
A method that gives a value, written without its parentheses as a statement,
`s.len;` or `void'(s.len);`, is read the same way, and a name alone that is
no task or function, `s;`, is an error at the name.
A constant function can also assign to a character with `s[i] = c`
(§6.16.2). Compound assignments and increments read the selected byte
before writing it back.

## What is not read yet

A construct iapyx does not read is reported as *unsupported*, apart from
the errors of the language, with the range of the construct; the
[coverage table](typing-coverage.md) lists each with a test that proves
it is reported where it is written. These include a
slice of a queue on the left-hand side of an assignment with out-of-range
or reversed bounds or a mismatched source length, a slice written by a
compound assignment or increment, a select after the slice on the
left-hand side or a slice on which a writing method is called, a
`foreach` over a dynamic array, a queue or an associative array in a
dimension that follows an empty loop variable,
classes, interfaces, randomize,
and any name or type in another scope. A packed struct can be returned and
selected from directly, as in `mk(7).a`, and so can a string, an unpacked
struct or an array.

A packed tagged union (IEEE 1800-2017 §7.3.2) is an integral type with its
tag in the most significant bits and the member it holds in the least.
An unpacked tagged union keeps the active member's index and its value.
The member may hold a string, a structure, an array or another union.
A `void` member has only the tag.
`tagged Member value` takes its type from an assignment, a type cast, the
other operand of a comparison or the other branch of `?:` (§11.9).
An assignment reaches it through parentheses, the branches of `?:` and the
expressions of a `min:typ:max` (§10.8). One that nothing gives a union, as
an operand of `+` or under a signing, a size or a `const` cast, is an
error of the language at the expression.
In `inside` and a constant function's `case`, a packed selector gives its type
to tagged items and range bounds. These comparisons use the whole packed
value, including the tag. For either kind of union, a pattern in
`case ... matches` or `if` can select by the tag alone or bind the
payload (§12.6). A member is read or written only while the union
holds it. The rules are in the
§7.3 section of [`typing-coverage.md`](typing-coverage.md).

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
  and compared with this crate. The coverage report gives the
  [case and comparison counts](typing-coverage.md#how-the-table-is-kept-true)
  and records [reference disagreements](typing-coverage.md#reference-disagreements).
