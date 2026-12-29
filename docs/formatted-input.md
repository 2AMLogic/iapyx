# The formatted input of `$sscanf` and `$fscanf`

`iapyx::scan` turns the input of an `$sscanf` or `$fscanf` call, a buffer of
bytes and a format, into the values the call assigns (IEEE 1364-2005
§17.2.4.3; IEEE 1800-2017 §21.3.3). It is a pure function: it takes the
destination types and the [`Context`](../iapyx/src/format/mod.rs) that `%t`
needs, and returns the assignments in order, what the call returns, how many
bytes it consumed and one diagnostic per broken rule. Nothing executes a
task and no file is read: a file caller passes the bytes it holds and seeks
to where `consumed` says, and a literal that did not match stays for the
next read. `$value$plusargs` converts by its own rules, in
[`iapyx::plusargs`](#plusargs).

`iapyx/tests/scan_differential.rs` writes its case table as one module, runs
it through both pinned references and compares what each call returned, the
position of the file after it and every destination, set to a pattern before
the call so that an unwanted write shows. Verilator holds two states in
every variable, so its expected values are the scanner's with `x` and `z`
read as 0.

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
  cargo test -p iapyx --test scan_differential -- --nocapture
```

`iapyx/tests/scan.rs` holds the refusals, the cursors, the digits and input
of any shape, and the round trip of [`display-formatting.md`](display-formatting.md)
through the formatter.

## Coverage

"Done" is every form the language gives the conversion. A conversion that is
refused ends the scan with a diagnostic and assigns nothing.

| Conversion | Status | Notes |
|---|---|---|
| `%d` | done | An optional sign, then decimal digits with `_` after a digit. A lone `x`, `X`, `z`, `Z` or `?` is the whole value, as a decimal literal reads it (§2.5.1). |
| `%b` `%o` `%h` `%x` | done | Digits of the base with `x`, `X`, `z`, `Z` and `?` (§2.5.1: `?` is `z`), `_` after a digit. A leading `x` or `z` digit extends the value, as in a literal. No sign. `%x` is `%h`. |
| `%c` | done | One byte, white space included; a width is ignored, as both references ignore it. |
| `%s` | done | White space skipped, then bytes up to the next white space or the width. As with `%c`, an integral destination keeps the low bits and pads on the left with zeros. For example, `"ab"` in 12 bits gives `12'h162`. |
| `%f` `%e` `%g` | done | The longest run of an optional sign, digits, a fraction and an exponent with digits; an exponent without digits ends the field before it. `inf` and `nan` are not numbers here. |
| `%t` | done | A real in the unit `$timeformat` set, or of the precision before any call of it, moved to the unit of the caller (§17.3.2). |
| `%u` `%z` | done | The words `%u` and `%z` write, read back: 32 bits a word, least significant first, `%z` with the word that marks the unknown bits after each (§17.1.1.2). Fewer bytes than the words need is the end of the input. |
| `%v` `%l` `%m` | refused | Written by the display tasks alone (§17.1.1); they read nothing. |
| `%B` `%D` `%H` and the other capitals | refused | §17.2.4.3 names the input conversions in lower case alone; the `or %D` of §17.1.1.2 is for output. |
| `%%` | done | A literal `%`. A width or `*` on it is malformed. |
| A letter that names no conversion, a dangling `%`, `-` or a precision | refused | |

| Feature | Status | Notes |
|---|---|---|
| Maximum field width | done | Counts every character the field consumes, the sign and `_` included. A width of 0 reads nothing, so the conversion fails. |
| `*` suppression | done | Reads the field and assigns nothing; it does not count. |
| White space in the format | done | Matches any amount of it in the input, including none. |
| A literal in the format | done | Matches the next byte exactly; white space is not skipped before it. A byte that does not match is not consumed. |
| What the call returns | done | The number of assignments, or `-1` when the input ended before any of them; a mismatch is not the end of the input. |
| Signed, unsigned and two-state destinations | done | The low bits of the value at the width of the destination, a negative decimal in two's complement; a two-state destination reads `x` and `z` as 0 (IEEE 1800-2017 §21.4.2). |
| A real destination | done | A number as a real, a real rounded away from zero at a half into an integral destination (§4.8.2). A number with an unknown digit has no real to give and is refused. |
| More digits than the destination holds | warning | The low digits are kept (§2.5.1), with a diagnostic. |

A width past 65536 is reported and held to the limit.

## Where the references part

Each row is a record of the differential test, which fails when a record
excuses no case. A record excuses a case for one reference only.

### iapyx does not read what Icarus Verilog 13.0 reads

| Case | Icarus Verilog | iapyx, and why |
|---|---|---|
| `-1` before any assignment | Only when the input is empty at the start | Also when the input ends after the literals or the white space of the format: the input ended before any assignment (§17.2.4.3), as C's `scanf` and Verilator return |
| `?` in a number | `x` | `z`: `?` is a synonym of `z` in a number (§2.5.1) |
| A real field ending in an exponent without digits | No field | The digits before the exponent, which ends the field |
| A time with a fraction under `%t` into a real | Rounded to a whole unit of the precision first | The value as read, in the unit of the caller (§17.3.2) |
| `x` and `z` into a two-state destination | Written | Read as 0 (IEEE 1800-2017 §21.4.2) |
| The words of a multi-word `%z` | In another order than it writes them | The order `%z` writes (§17.1.1.2); the case runs in Verilator alone |

### iapyx does not read what Verilator 5.054 reads

Icarus Verilog agrees with iapyx in these, except for the cases of the table
above.

| Case | Verilator |
|---|---|
| A capital conversion letter | Reads it |
| White space before a literal of the format | Skips it |
| The end of the input before `%c` | Reads the terminating NUL of a string |
| A decimal field with an `x` or `z` | Reads the digits after a leading one as the same field, and stops at a `z` after an `x` |
| An `_` before the first digit | Reads it |
| A sign alone, or a real field without digits | Reads 0 |
| A width of 0 | Reads without a limit |
| A number wider than 64 bits | Saturates; `_` ends a binary field at the second one |
| A time into an integral destination | Cuts the fraction |
| A real into an integral destination, a number into a real one | 0 |
| `%u` into a destination wider than a word | Reads one word |
| `%z` | Holds two states, so the word that marks the unknown bits is read and dropped |

### Cases the differential test leaves out

- For the integer `27670116110564329473` read into a real under `%d` (or
  `18000000000000801` under `%h`), iapyx rounds to the nearest binary64
  value, with bit pattern `43f8000000000001`. Icarus Verilog 13.0 gives
  `43f8000000000000` and Verilator 5.054 gives zero. The scanner unit test
  checks the rounding at this midpoint boundary.
- A `_` in a `%b` field, which Icarus Verilog 13.0 stops on, and a width
  past 32 bits, which it refuses: those cases run in Verilator alone.
- `$sscanf` with a format that has no conversion: Icarus Verilog refuses
  the call with fewer than three arguments and Verilator the extra argument,
  so each reference gets the form it builds.
- A conversion without a destination, which Verilator refuses to build;
  the unit test holds its behaviour.
- `%v`, `%m`, `%l` and a malformed conversion, which both references refuse
  or stop on; the unit test holds their behaviour.

## Plusargs

`iapyx::plusargs` evaluates `$test$plusargs` and `$value$plusargs` over an
ordered list of command-line arguments (IEEE 1800-2017 §21.6). Both
functions are pure; nothing executes a call yet. Only an argument that
starts with `+` takes part, and the `+` is not matched. Matching is by
prefix, case included, and the first argument that matches is used. Leading
NUL bytes of the string, the padding of an integral variable, are ignored.

`$test$plusargs` returns 1 on a match. `$value$plusargs` returns 0 when
nothing matches and leaves its variable alone. On a match it converts the
whole remainder of the argument:

| Conversion | Remainder |
|---|---|
| `%d` | An optional `+` or `-`, then decimal digits, with `_` after the first. A lone `x`, `z` or `?` without a sign is the whole value. |
| `%b` `%o` `%h` `%x` | An optional sign, then digits of the base with `x`, `z` and `?` (`z`), with `_` after the first. A leading `x` or `z` digit extends the value, as in a literal (§5.7.1). |
| `%e` `%f` `%g` | A decimal real, `inf` or `nan`, after any white space. |
| `%s` | Every byte, white space included. |

Each letter may be uppercase and may follow leading zeros (`%0H`). `%%` in
the text before the conversion is one `%`. An empty remainder is zero, or the
empty string. A value is zero-extended or truncated to its variable, a
negative one in two's complement (§21.6). A character the conversion does
not allow makes the whole value `'bx`, which is 0 in a two-state or real
variable (§21.6, §6.11.2, §6.12.1); no digits before it are kept. A real
rounds into an integral variable and an integer converts into a real one
(§6.12.1).

A format without one of these conversions returns 0 and assigns nothing.
Characters after the conversion are ignored. A numeric conversion into a
`string`, or `%s` into a `real`, returns nonzero and assigns nothing. Each of
these, and an illegal character, is reported as a `plusargs::Problem`.

### Where the references part

`iapyx/tests/plusargs_differential.rs` passes one argument list to both
pinned references and compares what each call returned and every variable.
Verilator holds two states, so `x` and `z` are compared as 0.

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
  cargo test -p iapyx --test plusargs_differential -- --nocapture
```

| Case | iapyx | Icarus Verilog 13.0 | Verilator 5.054 |
|---|---|---|---|
| An illegal digit after a valid one (`1q` under `%d` `%o` `%h` `%b`) | `'bx` | `'bx`, with a warning | Keeps the leading digits: `8'h01` |
| `x` from an illegal digit into `int` | 0 | Writes `x` | Keeps the leading digits |
| `x` and `z` digits into `int` | 0 | Writes them | 0 |
| A real followed by other characters (`1.5abc`, `1_000.5`) | 0.0 | The leading number, with a warning | The leading number |
| `+7` under `%d` | 7 | `'bx` | 7 |
| `_10` under `%d` | `'bx` | `'bx` | 10 |
| ` 12` under `%d` | `'bx` | `'bx` | 12 |
| `?` under `%d` | `z` | `x` | 0 |
| `-` alone under `%d` | `'bx` | 0 | 0 |
| An empty remainder under `%h` | 0 | `'bx` | 0 |
| `-5` under `%h` | Two's complement | Two's complement | 5 |
| A decimal number wider than 64 bits | The low bits | The low bits | Saturates |
| `%d` into a `real` | The number | The number | The integer's bits as a `real` |
| A real into an integral variable | Rounded | Rounded | 0 |
| `%d` or `%f` into a `string` | Leaves it alone | Aborts at runtime | Stores the remainder as text |
| `%s` into a `real` | Leaves it alone | Aborts at runtime | Reinterprets the packed string bits as a `real` |

The test leaves the incompatible destination calls out of the Icarus Verilog
run. It also omits `%00d`, `%%`, a width such as `%5d`, a format that ends
before its conversion and `%c`, which abort Icarus Verilog. Verilator handles
these format strings as iapyx does.
