# Explicitly seeded random functions

`iapyx::random::Distribution::sample(&mut seed)` returns a signed 32-bit
value and an optional parameter warning. The caller owns the `u32` seed
bits. Any of the eight functions can take the seed left by any other.
In HDL these calls have a signed integer type and require run-time execution.
Kernel dispatch, HDL lvalue writeback and four-state argument conversion
await the kernel. Seedless `$random` and the SystemVerilog `$urandom` family
have separate state requirements.

IEEE 1364-2005 §17.9.1–3 (Table 17-17) and IEEE 1800-2017 §20.15.1–2
and Annex N (Table N.1) specify the following draws. Each uniform draw
replaces an incoming zero seed with 259341593 and advances the seed to
`69069 × seed + 1` modulo 2³². If `f` is the top 23 bits of the new seed
divided by 2²³, the fraction used in the calculation is
`f + (1 + f) × 2⁻²³`. All further real arithmetic uses binary64.

| Call | Draw and seed consumption |
| --- | --- |
| `$random(seed)` | One uniform draw over the full signed 32-bit range. |
| `$dist_uniform(seed, start, end)` | One draw over inclusive bounds. Equal or reversed bounds return `start` and preserve the seed. |
| `$dist_normal(seed, mean, deviation)` | Draw pairs in the unit disk by rejection, use the first polar normal variate, scale by the deviation and add the mean. Zero and negative deviations consume the same draws as positive ones. |
| `$dist_exponential(seed, mean)` | One uniform draw, transformed by its negative logarithm and scaled by the mean. |
| `$dist_poisson(seed, mean)` | Multiply successive uniform draws until the product is at most exp(−mean). Return the number drawn after the first. |
| `$dist_chi_square(seed, degrees)` | Odd degrees consume a squared standard normal first. Each pair of degrees adds twice a unit-mean exponential draw. |
| `$dist_t(seed, degrees)` | Draw the chi-square denominator first, then divide a fresh standard normal by the square root of the denominator over its degrees. |
| `$dist_erlang(seed, stages, mean)` | Take the negative logarithm of the product of `stages` draws and scale it by `mean / stages`. |

## Parameters and conversions

Nonpositive exponential or Poisson means, chi-square or t degrees, and
Erlang stage counts return zero with a warning and preserve the seed.
Both standards also require a positive Erlang mean. Their algorithm
checks only the stage count. With positive stages and a nonpositive mean,
iapyx reports the domain warning and retains the algorithm's value and
seed updates. For example, from seed 1, three stages with mean −12 give
−54 and seed `c35937cc`. A zero mean gives 0 and the same next seed.

Uniform conversion follows §17.9.3 and Annex N.2. It expands the upper
bound when possible, shifts the lower bound when only the upper bound is
at the signed maximum, and rescales through a width of 2³² for the full
range. It subtracts one before truncating a negative draw, including an
exact negative integer. Other real-valued distributions round the magnitude
with a half-unit bias and restore the sign.

The standards' C algorithm gives no portable integer result for a floating
conversion outside the destination's range. For instance, the corrected
fraction can exceed one, or a many-stage Erlang product can underflow before
the logarithm. iapyx saturates at the signed limits and converts NaN to
zero. The draws already consumed still determine the next seed.

## Verification

The ordinary Rust test reads 128 fixed result/seed pairs for each function
from each of five initial seeds (0, 1, −1 and both signed extremes).
The vectors were calculated independently from the equations in §17.9.3.
The typical parameters in function order are uniform (−8, 13), normal
(−3, 7), exponential 12, Poisson 8, chi-square 7, t 5 and Erlang (3, 12).
Separate checks cover parameter boundaries, seed reset and interleaving,
and a mixed stream through all eight functions. Both CI architectures
run these checks with `cargo test -p iapyx --test random` as part of the
workspace suite.

The SystemVerilog fixture assigns the return to an integer and prints it
and the updated seed in the next statement. Icarus Verilog 13.0 and
Verilator 5.054 agree with iapyx on all 4,480 typical distribution calls
and on the result and seed for the parameter boundary cases. Icarus also
matches all 640 seeded `$random` draws. Verilator differs on both fields
for those draws, including the first call from seed 1.

| Seeded `$random` from 1 | Signed result | Next seed (hex) |
| --- | ---: | --- |
| IEEE full-range uniform, iapyx and Icarus 13.0 | −2147414528 | `00010dce` |
| Verilator 5.054 | 612369497 | `5fa24450` |

The differential test checks Verilator's `$random` against its recorded
stream. Its full-range `$dist_uniform` is checked against iapyx. With the
[pinned simulators](../tools/oracle/README.md) installed, run the same
comparison as the oracle CI job with

```sh
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 cargo test -p iapyx --test random_differential -- --nocapture
```
