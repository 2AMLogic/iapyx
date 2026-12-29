# The file table

`iapyx::files::FileTable` holds the open files of one simulation instance and
implements `$fopen` with and without a mode, `$fclose`, `$fgetc`, `$ungetc`,
`$fgets`, `$fscanf`, `$fread`, `$fseek`, `$ftell`, `$rewind`, `$feof`,
`$ferror`, `$fflush` and the bytes of `$fwrite` (IEEE 1364-2005 §17.2; IEEE
1800-2017 §21.3). The clauses below are those of 1364-2005. Nothing executes a call yet.

A table resolves relative paths against the directory it was made with and
never changes the working directory. Its caller says where the standard input,
output and error go. Tables share no state (`docs/batching.md`, §2).

## Descriptors

| Descriptor | Layout |
|---|---|
| File descriptor, `$fopen` with a mode | Bit 31 set, a number below it. 0, 1 and 2 are the standard input, output and error, always open; a file takes the lowest free number from 3, and 1024 numbers exist. |
| Multichannel descriptor, `$fopen` without a mode | One bit of 1 to 30, the lowest free one. Bit 0 is the standard output and bit 31 is reserved. Descriptors are combined with `\|`, and a write reaches every open channel. |

`$fopen` returns 0 for a file that cannot be opened. The modes are those of
§17.2.1; `b` changes nothing.

## What the standard leaves open

| Point | iapyx |
|---|---|
| `$fgets` into a variable that is not a whole number of bytes | The partial byte is not used (§17.2.4.2) |
| `$fgets` that reads nothing | Returns 0 and the variable keeps its value |
| `$fread` that the file ends inside an element | The bytes there are fill it from its most significant end, the other bits keep their value, and the bytes are counted |
| `$fread` into a memory | Loads from `start`, or the lowest address, upwards, whichever way the range is declared. A `start` outside the memory or a negative `count` reads nothing; a `count` past the end stops at the end |
| `$ftell` after `$ungetc` | The position less the bytes pushed back, -1 when that is before the file |
| `$fseek`, `$rewind` | Drop the bytes pushed back and the end of file. A move before the start of the file, or an operation other than 0, 1 and 2, returns -1 and moves nothing |
| `$feof` | 1 once a read has asked for a byte past the end; -1 for a descriptor that is not open |
| `$ferror` | The error number of the operating system and its description for the most recent operation on the descriptor, 0 when that succeeded. For a descriptor that is not open, the 0 of `$fopen` included, the last failure that had no open file |
| `$fclose` of a standard stream | Fails, and the stream stays open |
| `$fseek`, `$ftell` of a standard stream | -1 |

## Where the references part

`iapyx/tests/file_differential.rs` runs one module through both pinned
references and makes the same calls on a table.

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
  cargo test -p iapyx --test file_differential -- --nocapture
```

Icarus Verilog 13.0 prints every line the table gives, the return values at
the end of a file, on a missing file and after a seek included. Each row below
is a record of the test against Verilator 5.054, which fails when a record
excuses nothing.

| Case | iapyx, with Icarus Verilog | Verilator 5.054 |
|---|---|---|
| `$fseek` before the start of the file (§17.2.5) | -1, the position stays | 0, and `$ftell` gives the negative offset |
| `$ferror` (§17.2.7) | The last operation on the descriptor | The last error number of the process, with a description cut short |
| `$feof` of a descriptor that is not open (§17.2.8) | -1 | 1 |
| `$fgets` into a variable that is not a whole number of bytes (§17.2.4.2) | Uses the whole bytes | Reads a byte for the partial one |
| `$fseek` after `$ungetc` (§17.2.5) | Drops the byte pushed back | Keeps it |
| Writing to a file opened `r+` after a read (§17.2.1) | At the position | At the start of the file |
| `$fread` that ends inside an element or a variable (§17.2.4.4) | Fills from the top and counts the bytes | Leaves the value and returns 0 for it |
| `$fread` with a `start` outside the memory (§17.2.4.4) | Reads nothing | Reads a byte |
| Descriptor numbers (§17.2.1) | From 3, and from bit 1 | Other numbers, channels from bit 30 down |

The test leaves calls on a closed descriptor out of the Verilator run, which
can crash on them. Icarus Verilog does not build `$fread` with an empty
`start` before a `count`; `iapyx/tests/files.rs` covers it.
