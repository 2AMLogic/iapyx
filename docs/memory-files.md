# The memory files of `$readmemb` and `$readmemh`

`iapyx::memfile` reads the file of a `$readmemb` or `$readmemh` call into the
writes the task makes, and writes the words of a memory as `$writememb` and
`$writememh` write them (IEEE 1364-2005 §17.2; IEEE 1800-2017 §21.4 and
§21.5). It is a pure function of the text of the file, the declaration of
the memory and the two optional addresses of the call. Nothing executes a
task yet, no path is resolved, and the memory is an unpacked array of
integral elements: a multidimensional or associative one, a `real` element,
`$fread`, `$fscanf` and `$sreadmemh` are not read.

`read` holds no state between calls, so a batched run reads one file into
every lane ([batching.md](batching.md), §2).

`iapyx/tests/memfile.rs` holds every rule of the format and of the
addresses, each for a range declared `[0:N]`, `[N:0]` and one that does not
start at zero. `iapyx/tests/memfile_differential.rs` runs its case table
through both pinned references: each case preloads its memory, loads the
file, prints every word and writes the memory back, and the reader's words
and the writer's text are compared with what each reference prints and
writes. A range declared `[N:0]` with no address in the call loads from
address 0 upwards; with that reversed, the test fails against both
references.

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
  cargo test -p iapyx --test memfile_differential -- --nocapture
```

## The file format

"Done" is every form the standard gives, and it loads with no diagnostic.
A rule broken is a warning or an error, at the line and column of what broke
it; an error ends the load there.

| Construct | Status | Notes |
|---|---|---|
| White space | done | space, tab, new line, carriage return and form feed. |
| `//` comment | done | |
| `/* */` comment | done | Does not nest. |
| Binary digits | done | `0`, `1`, `x`, `X`, `z` and `Z`, with `_` anywhere in a word. |
| Hexadecimal digits | done | `0` to `9`, `a` to `f` in either case, `x`, `X`, `z` and `Z`, with `_` anywhere in a word. |
| `@` address | done | Hexadecimal digits in either case, in a binary file too. They follow the `@` at once: no white space, comment or `_` comes between. Digits that follow an address with no white space are part of it. |
| A word shorter than the element | done | Extended with zeros. |
| A word wider than the element | warning | Keeps its low digits, with a warning at the word. Nine hexadecimal digits fill 33 bits; a tenth is one too many. |
| A comment the file does not close | warning | A warning at the `/*`; the comment ends with the file, and the words before it are loaded. |
| `?` | error | A digit of no base here. Both references refuse it. |
| Any other character | error | Ends the load; the words before it stay written. |

A word is wider than the element when it has more digits than the element
takes. IEEE 1800-2017 §21.4 gives no rule for it; the low digits are kept
because both references keep them, and the warning is iapyx's own.

## The addresses

The range of the call runs from its start address, or the lowest address of
the memory, to its finish address, or the highest address.

| Rule | Status | Notes |
|---|---|---|
| No address in the call | done | The lowest address of the memory, upward, for a range declared `[N:0]` too (IEEE 1800-2017 §21.4). |
| A start address alone | done | Upward to the highest address. |
| A start and a finish | done | Downward when the start is above the finish. |
| An `@` address | done | Moves the next word; the direction stays the call's. |
| An `@` address outside the range of the call | error | Ends the load; the words before it stay written (IEEE 1800-2017 §21.4). |
| More words than the range holds | warning | The words past its end are not loaded. |
| Fewer words than the range holds | warning | In a file with no `@` address; the addresses the file does not reach keep their value (IEEE 1800-2017 §21.4). |
| Fewer words in a file with an `@` address | done | No diagnostic: the clause states the warning for a file with no address. |
| A start or finish that is not one of the memory's addresses | error | Nothing is loaded. |
| A two-state element | done | `x` and `z` read as 0 (IEEE 1800-2017 §21.4.2). The reader is told by [`Memory`](../iapyx/src/memfile/mod.rs) that the element is two-state, and the words it returns are the words the memory holds. |
| Negative addresses | done | An address is a signed 64-bit integer. |

## The writer

`write` returns the text of `$writememb` or `$writememh` (IEEE 1800-2017
§21.5, §21.5.3): one word a line with every digit of the element's width, as
`%b` or `%h` write them ([display-formatting.md](display-formatting.md)),
from the lowest address up, or from `start` to `finish`, downward when the
start is above the finish. No address is written, as the range of an unpacked
array is its declaration's. An address of the call that is not one of the
words' is an error, and nothing is written. Reading what the writer wrote
gives the same memory at the widths 1, 8, 33 and 128 with the four states.

A hexadecimal digit with some unknown bits is written `X` or `Z`, as `%h`
writes it, and reads back as four unknown bits: a hexadecimal file keeps an
unknown digit whole and loses the known bits beside it in the same digit.
Icarus Verilog writes the same text. A binary file keeps every bit.

## Where the references part

The rows of loaded words and of stopped runs were read from the pinned
references on 2026-12-25. For each loaded word that differs, the test pins
the address and the expected values for both iapyx and the reference. It
compares all other words directly, including those left at their preload.
The rows of diagnostics, and of the writer where its testbench does not go,
were read the same day and nothing holds them but this table.

### iapyx does not load what Icarus Verilog 13.0 loads

| Case | Icarus Verilog | iapyx, and why |
|---|---|---|
| An `@` address above 2^63 in a memory with negative addresses | Wraps it to 64 bits and reads it as signed, so `@fffffffffffffffe` is the address -2 | Outside the memory, an error that ends the load (IEEE 1800-2017 §21.4: the address is a hexadecimal number) |

On every other case of the differential test the words are the same. The
diagnostics are not compared, and they differ:

| Case | Icarus Verilog | iapyx |
|---|---|---|
| A range declared `[N:0]` with no address in the call | Warns that the behaviour changed in 1364-2005 | Nothing to warn about: the clause decides |
| A word wider than the element | Warns of the first one | Warns of each |
| A comment the file does not close | Nothing | A warning |

### iapyx does not load what Verilator 5.054 loads

Icarus Verilog agrees with iapyx in every row but the first.

| Case | Verilator | Behind iapyx |
|---|---|---|
| An `x` or `z` digit | Reads it as 0 | Keeps it: the element is four-state, and the conversion of IEEE 1800-2017 §21.4.2 is for a two-state element |
| An `@` address outside the range of the call, inside the memory | Loads it | An error that ends the load (IEEE 1800-2017 §21.4) |
| A word past the finish address of the call, inside the memory | Loads it | Not loaded, with a warning |
| An `@` that white space or a comment follows | Reads it as no address and goes on | An error (IEEE 1800-2017 §21.4: no white space after `@`) |
| `_` in an address | Skips it | An error |
| A stray `/` | Skips it and goes on | An error that ends the load |

The test compares Verilator's words with the reader's on a two-state
element, since Verilator holds two states in every element whatever its type.

### Where Verilator 5.054 ends the run

Verilator prints `%Error` and stops on the cases below, so the differential
test leaves them out of its testbench for Verilator, runs each alone and
checks only that the run fails. Their words are compared with Icarus Verilog.

| Case |
|---|
| A word past the last address it may take: past the memory, past the finish address of the call, or past an `@` address |
| An `@` address outside the memory, or one no memory can have |
| A `start` or `finish` of the call outside the memory |
| A character that is not a digit of the base: `g` in a hexadecimal file, `2` in a binary file, `?` and `*` |
| An unknown digit in an address |
| A range with a negative address |

A stray `#` is the one character Verilator does not stop on. It ends the load
there without a word, which is what Icarus Verilog does with an error.

Verilator also warns on a load that ends exactly at the finish address of a
descending call, which is complete.

### The writer in the references

| Case | Icarus Verilog 13.0 | Verilator 5.054 | iapyx |
|---|---|---|---|
| The first line | A comment with an address, `// 0x00000000` in every case probed | The first word | The first word: a comment is nothing a reader needs |
| `x` and `z` | Written as `%h` and `%b` write them | The model is two-state and cannot hold them | Written as `%h` and `%b` write them |
| An address of the call outside the memory | An error; writes no file | Clamps the range to the memory and writes what it can | An error; writes nothing |

Each reference writes to its own directory. The test passes its expected
memory to the iapyx writer and compares the resulting text with the file
from that reference, dropping Icarus Verilog's address comments.
