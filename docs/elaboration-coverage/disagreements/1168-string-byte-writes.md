| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A procedural write to a bit or part of a string character, `s[0][0] = 0;` or `s[1][3:0] += 3;` | Rejects the bit write for having too many indices and the part-select write for assigning to part of a string | Accepts both with `--lint-only` | Elaborates both, consistent with writes in constant functions | IEEE 1800-2017 §6.16 describes an indexed string character as a byte. See `tests/elaboration_differential/string_byte_writes.rs::bit_and_part_select_writes_to_a_string_byte`. |
