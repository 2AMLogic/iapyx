# The text of the display tasks

`iapyx::format` turns the argument list of a `$display`-family task into the
bytes it writes (IEEE 1364-2005 §17.1.1; IEEE 1800-2017 §21.2.1). It is a
pure function. Nothing executes a task yet: there is no kernel, no `$monitor`
or `$strobe` scheduling and no file descriptor. `$sformatf` with constant
arguments is evaluated, and [String destinations](#string-destinations) gives
the value `$swrite`, `$sformat` and `$sformatf` leave behind.

`iapyx/tests/display_differential.rs` writes its case table as one module,
runs it through both pinned references and compares each case byte for byte.
No entry of the normalisation list of [comparison.md](comparison.md) applies.

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
  cargo test -p iapyx --test display_differential -- --nocapture
```

Where the standard does not settle a detail, the text is the one Icarus
Verilog 13.0 writes.

## Coverage

"Done" is every form the language gives the conversion. "Partial" names what
is left. A conversion that is not rendered is left in the text as `<%d>` and
has a diagnostic.

| Conversion | Status | Notes |
|---|---|---|
| `%d` `%D` | done | A real is rounded away from zero at a half. NaN and infinity are refused. |
| `%b` `%o` `%h` `%x` | partial | A real is written as 64 bits; one that 64 bits cannot hold is refused. |
| `%c` | partial | A real or a string variable is refused. |
| `%s` | partial | A real is refused. |
| `%e` `%f` `%g` | done | With flags, width and precision, as C's `printf`. |
| `%t` | done | Takes the `$timeformat` state, the time unit and the precision. An integral time is cut after the last decimal; a real is rounded. |
| `%v` | partial | One bit, from a plain value (strong) or a net with its two strength levels. The `L` and `H` forms are not written. |
| `%m` | done | The scope name is given by the caller; without one it is refused. |
| `%l` | done | The `library.cell` binding is given by the caller; without one it is refused. |
| `%u` `%z` | partial | Integral values. A real or a string variable is refused, as are a width and `-`. |
| `%p` `%0p` | partial | Writes scalars, unpacked arrays and structures (§21.2.1.7). Tagged unions await type support. |
| `%%` | done | |

| Feature | Status | Notes |
|---|---|---|
| Automatic width of `%d` | done | From the size and the signedness of the argument. |
| Explicit width, `%0`, `-` | done | |
| Unknown digits | done | `x`, `X`, `z` and `Z` per digit, and per value for `%d`. |
| String escapes | done | Decoded by `iapyx_syntax::string::unescape` before the call. |
| Arguments without a format | done | In the base of `$display`, `$displayb`, `$displayo` or `$displayh`. |
| Empty arguments | done | One space each. |
| Format strings in later positions | done | A string literal is a format string; a string variable is not. |

## Assignment-pattern output

IEEE 1800-2017 §21.2.1.7 allows implementation choices in the spelling
of a pattern. iapyx prints unpacked arrays positionally in declaration
order and writes each structure field as `name:value`. Associative arrays
print their keys in the declared index order, followed by the explicit default
if present. Wildcard indices sort by their unsigned, zero-extended bit values.
An empty array prints as `'{}`. An unpacked aggregate left over after the
format string uses the same representation.

Strings are quoted and escaped. A named enum value prints its identifier.
Other known integral values print in decimal at the top level of `%p` and
in hexadecimal inside a pattern or under `%0p`. A value containing X or Z
prints as a sized binary literal so each unknown bit survives. A string
literal passed directly to the formatter has its packed integral value.
Whole-valued finite reals keep a decimal point, and infinities print as
`1e999` or `-1e999`, so those values can be read back as reals. NaNs print
as `$bitstoreal` calls with their original 64-bit encodings.

Verilator 5.054 agrees on the scalar and ascending-array constants in
`sformat_differential`. It prints a descending unpacked array from its
lowest index first, whereas iapyx uses the declaration order that a positional
assignment pattern takes (§10.9.1). In an array of enums, Verilator prints
the numeric encodings and iapyx prints the enum names. Icarus Verilog 13.0
warns that `%p` is unknown when formatting an integer at runtime and refuses
constant `$sformatf` calls. Its constant evaluator also refuses
`$bitstoreal` in real parameter initializers.

## Widths and flags

Neither standard says what a width other than zero does to `%b`, `%o` and
`%h`, so iapyx does what Icarus Verilog does:

- A width pads the digits of the automatic size. `%5h` of the 8-bit 5 is
  `"   05"`. It never cuts.
- A `0` before the width pads with zeros: `"00005"`.
- `%0h` drops leading zeros, and so does a `0` with `-`: `%-05h` is `"5    "`.

For `%d`, a width replaces the automatic one.

## Arguments that do not match

| Case | What is written | Behind it |
|---|---|---|
| A conversion without an argument | `<%d>`, with a diagnostic | Icarus Verilog writes this and warns; Verilator refuses the program. |
| An argument no conversion consumes | The argument, in the base of the task, where it stands | IEEE 1364-2005 §17.1: arguments are written in order. Both references. |
| A letter that names no conversion | `<%q>`, consuming no argument, with a diagnostic | Icarus Verilog writes this and warns; Verilator refuses the program. |
| A `%` that ends the string | `%`, with a diagnostic | Icarus Verilog. |
| A precision on anything but `%e`, `%f`, `%g` | `<%.3d>`, consuming the argument, with a diagnostic | Icarus Verilog warns and ignores it; refused here. |

A width past 65536 or a precision past 1024 is held to the limit and
reported. Widths also stop padding once a call has written 16 MiB.

## Where the references part

Each row is a record of the differential test, which fails when a record
excuses no case. A record excuses a case for one reference only.

### iapyx does not write what Icarus Verilog 13.0 writes

| Case | Icarus Verilog | iapyx, and why |
|---|---|---|
| `%d` of a signed 1-bit value | One place | Two, for the sign of `-1` (IEEE 1364-2005 §17.1.1.3). Verilator agrees. |
| A string variable after a format string | Reads it as a format | Writes it: only a literal is a format string (IEEE 1364-2005 §17.1.1). Verilator agrees. |
| `%v` of a value that is not a net | Refuses it | Writes it with the strong strength. Verilator writes it another way too, so only the text above stands behind it. |
| `%h` of `$time` | Drops the leading zeros | All 16 digits of the 64-bit value (IEEE 1364-2005 §17.1.1.3, §17.7.1). |
| `%t` of a negative time | Misplaces the sign, as in `0.0-` | `-0.00`, the number itself. Verilator reads the time as unsigned. |

### iapyx does not write what Verilator 5.054 writes

Icarus Verilog agrees with iapyx in these, except for the cases of the table
above.

| Case | Verilator |
|---|---|
| A zero byte, from `%c`, `%u` or `%z` | Ends the text of the statement there |
| `%u` and `%z` of unknown bits | Is two-state |
| `%v` | Four characters, without the strength of the net |
| `%c` of a negative value | Does not extend the sign |
| `%t` of a negative or unknown value, or one wider than 64 bits | Reads it as 64 unsigned known bits |
| `%012t` | Pads on the right |
| A width on `%c` | Ignores it |
| `%-d` | No padding |
| A width or `-` on `%b`, `%o`, `%h` | Pads the shortest digits with zeros |
| A zero flag on a negative `%d` | Puts the zeros before the sign |
| A real under `%d`, `%h`, `%o`, `%b` | Pads to an integer width |
| A real or `$realtime` without a format | `%g` |
| `%E` and `%G` | Write a small `e` |
| An empty first argument | Writes nothing for it |

Verilator builds no model for `%c`, `%f` or `%t` of a `z` constant, or for a
width before `%m`; those cases run in Icarus Verilog alone.

### Cases the differential test leaves out

- A negated real zero. Icarus Verilog computes `-0.0` as `0.0`; iapyx writes
  `-0`, as C does.
- A `%t` after a `%-12t` in one format: Verilator carries the `-` on to it.
  The table keeps them apart.
- What one reference refuses or only warns about: the rows of the table of
  arguments that do not match and `%l`. `iapyx/tests/display_format.rs`
  holds their behaviour.
- A net with an ambiguous strength is compared with Icarus Verilog alone, under
  the `%v` row.

## String destinations

`$swrite{,b,o,h}` takes a `$display` list in the base of the task, so
`display` gives its text. `$sformat` and `$sformatf` take a format argument
first, read as a format string whether it is a literal or not, and no other
argument is one (IEEE 1800-2017 §21.3.3): `sformat` gives their text. A
string variable in a `$swrite` list is therefore written as text, and the same
variable as the format of `$sformat` is read.

| Destination | Value | Function |
|---|---|---|
| `string` | The text without its zero bytes (IEEE 1800-2017 §6.16) | `string_value` |
| Packed, any width | As from a string literal: the last byte least significant, zero filled or cut on the left, zero bytes kept (IEEE 1364-2005 §3.6, §5.2.3; IEEE 1800-2017 §5.9) | `packed_value` |

`$sformatf` returns a `string`, so its result has lost its zero bytes before a
packed destination takes it, where `$sformat` and `$swrite` keep them.

### `$sformatf` as a constant

It has a value in a parameter, a localparam and a generate condition when
every argument is constant. `%m` writes the generate block or instance it
stands in, followed by the function's name inside a constant function. A time
literal and `%t` are read in the time scale of that scope. `%t` has no
`$timeformat` to read, and takes the precision of the scope, not the finest
precision of the design. A conversion that cannot be rendered is an error: one
with no argument, with an argument or flags it does not take, with an unknown
letter, or one not supported there. A `%` that ends the format is written as
`%`, and a width or precision past the limit is held to it; both give a value.
An argument left over is written as it is, without the warning §21.3.3 asks
for. None of these has a warning: constant evaluation has none yet.

IEEE 1800-2017 §11.2.1 allows calls of constant system functions, and no
clause consulted for this change says whether `$sformatf` is one. iapyx
evaluates it, as Verilator 5.054 does for the forms in the differential test.
Icarus Verilog 13.0 refuses it or aborts.

### Where the references part

`iapyx/tests/sformat_differential.rs` writes each destination, compares what
it holds, and compares the constants. It records each difference and fails
when a record excuses no case.

| Case | Reference | Behind iapyx |
|---|---|---|
| A zero byte from `%c` or `%u` | Icarus Verilog ends the value there, in a `string` and a packed destination | §6.16 removes zero bytes from a string and keeps the rest; a packed value holds them (§5.9) |
| A zero byte from `%c` or `%u` | Verilator keeps it in a `string` | §6.16 |
| A text longer than a packed destination | Verilator keeps the first bytes | §5.9: cut on the left |
| A string variable in a `$swrite` list | Icarus Verilog reads it as a format | Only a literal is a format string there (IEEE 1364-2005 §17.1.1) |
| A literal after the format of `$sformatf`, or of `$sformat` | Verilator reads it as a format, and so does Icarus Verilog in `$sformatf` | §21.3.3: only the format argument is one |
| Arguments left over in `$sformat` | Icarus Verilog drops them | §21.3.3 asks for a warning and leaves the text open |
| A constant shorter than its packed type | Verilator gives 0 | §5.9: zero filled on the left |
| A `%` that ends the format | Verilator drops it from a constant | It is written, as Icarus Verilog writes it in `$sformat` |
| A width past 65536 | Verilator applies all of it | The limit on a field, above |
| `%h` of a 64-bit variable given `$sformatf("a")` | Verilator writes `61`, without the leading zeros | All 16 digits (IEEE 1364-2005 §17.1.1.3) |

What a reference does not build, and so is not compared there:

- Icarus Verilog 13.0: any constant `$sformatf`, and the string of `$sformatf`
  assigned to a packed variable without a cast.
- Verilator: a constant `$sformatf` with a format that is not a literal, with
  `%m`, or longer than its packed type, and the string of `$sformatf` assigned
  to a packed variable of 20 or 16 bits (it does at 64).
