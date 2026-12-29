# VPI value formats

`iapyx::vpi_value` converts between a simulation value and the value formats
of `vpi_get_value` and `vpi_put_value` (IEEE 1800-2017 §38.15, §38.34, Table
38-3). It takes plain Rust types; the C structures, object lookup and the
scheduling of a write are not part of it.

The Icarus Verilog behaviour below was observed on the pinned 13.0 with a
VPI module writing with `vpiNoDelay`. Verilator was not measured.

## Reads

| Format | Integral value | Real value |
|---|---|---|
| binary, octal, hex string | every digit of the width; a digit with unknown bits is `x`, `X`, `z` or `Z` (Table 38-3) | the rounded integer |
| decimal string | signed where the object is; `x`, `X`, `z` or `Z` if any bit is unknown | the rounded integer |
| integer | `x` and `z` are 0 (§38.15), then sign or zero extension; the low 32 bits of a wider value | the rounded integer's low 32 bits |
| real | the whole value, with `x` and `z` as 0 (§6.12.2), signed where the object is | itself |
| string | a byte for every eight bits, `x` and `z` as 0; leading zero bytes dropped, any other zero byte a space | `%.16g` |
| vector | `ceil(width/32)` words, least significant first; bits above the width are 0 | the rounded integer |

Choices the standard leaves open, and differences from Icarus:

- **Integer of a wide value.** The low 32 bits, as Icarus.
- **Real of a value with unknown bits.** `x` and `z` count as 0 before the
  sign is taken. Icarus reads an 8-bit signed `1000000x` as `-0`; iapyx
  reads `-128`.
- **A real in an integer or bit format** is rounded away from zero at a half.
  A positive integer takes its unsigned width. A negative integer takes its
  signed two's-complement width, with a minimum of 64 bits. For `-2^63`,
  both iapyx and Icarus return 64 binary digits and hex `8000000000000000`.
- **String formats for a real.** For `2.5`, Icarus returns binary `11` and
  hex `3`. It reports `vpiOctStrVal` and `vpiStringVal` as unsupported and
  leaves each string pointer null in a freshly zero-initialized result.
  iapyx returns octal `3` for the rounded integer and the text `2.5` for
  the real itself (§38.15).
- **A NaN or an infinity** read in an integer or bit format is 64 bits of
  `x`, so an integer read gives 0. Icarus reads a NaN as the bits of the
  least 64-bit integer.

## Writes

| Format | Integral object | Real object |
|---|---|---|
| binary string | digits `0 1 x X z Z`; see below | the unsigned number, `x` and `z` as 0 |
| integer | sign extended or truncated, also into an unsigned object | the number |
| real | rounded, two's complement, all `x` for a NaN or an infinity | itself, NaN and infinity included |
| string | the last byte lowest; zeros above, or the high bits cut off | `NotForReal` (illegal by §38.34) |
| vector | exactly `ceil(width/32)` words; bits above the width ignored | `NotForReal`: no width to read it in |

A write returns the new value or a `PutError`; none panics. Octal, decimal
and hexadecimal strings cannot be written yet. A two-state object takes `x`
and `z` as 0 when the value is stored, which is not done here.

| Written | iapyx | Icarus |
|---|---|---|
| short binary string (`11`, `x1`, `z1` into 8 bits) | extended with 0, or with a leading `x` or `z` | the same |
| long binary string written to an integral object | low bits kept | the same |
| empty binary string | `Empty` | assertion failure |
| binary string of more than `u32::MAX` digits written to a real | `TooManyDigits` | unmeasured |
| `1_0` | `BadDigit` | assertion failure |
| `12ab`, `?`, ` 1` | `BadDigit` | all `x` (`12ab` with a warning) |
| `-1` | `BadDigit` | all ones |
| short or long string, empty string | filled with zeros or cut off | the same |
| vector array of the wrong length | `WordCount` | not measured: C passes no length |

## Time

`SimTime` splits a 64-bit count of time precision units into the `high` and
`low` halves of `vpiSimTime`, and joins them again.
