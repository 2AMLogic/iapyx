# The text of the display tasks

`iapyx::format` turns the argument list of a `$display`-family task into the
bytes it writes (IEEE 1364-2005 §17.1.1; IEEE 1800-2017 §21.2.1). It is a
pure function. Nothing executes a task yet: there is no kernel, no `$monitor`
or `$strobe` scheduling, no file descriptor, and `$sformatf` is not evaluated
as a constant.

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
| `%p` | refused | An assignment pattern needs an aggregate value, which no argument type carries. |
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
  arguments that do not match, `%p` and `%l`. `iapyx/tests/display_format.rs`
  holds their behaviour.
- A net with an ambiguous strength is compared with Icarus Verilog alone, under
  the `%v` row.
