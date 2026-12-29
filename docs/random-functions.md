# Random functions

Two families with separate state: the [explicitly seeded legacy
functions](#explicitly-seeded-legacy-functions) and the [SystemVerilog
generators](#systemverilog-generators).

## Explicitly seeded legacy functions

`iapyx::random::Distribution::sample(&mut seed)` returns a signed 32-bit
value and an optional parameter warning. The caller owns the `u32` seed
bits. Any of the eight functions can take the seed left by any other.
In HDL these calls have a signed integer type and require run-time execution.
Kernel dispatch, HDL lvalue writeback and four-state argument conversion
await the kernel. Seedless `$random` has separate state requirements. The
SystemVerilog `$urandom` family is [below](#systemverilog-generators).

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

### Parameters and conversions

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

### Verification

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

## SystemVerilog generators

`iapyx::random::Generator` is the random number generator of one process,
object or initialization context. It provides the draws and state calls of
IEEE 1800-2017 §18.13 and the seeding of §18.14.

| HDL | Rust |
| --- | --- |
| `$urandom`, `$urandom(seed)` | `urandom(None)`, `urandom(Some(seed))`. A seed restarts the generator and the call returns the first draw of that seed. |
| `$urandom_range(max)`, `$urandom_range(max, min)` | `urandom_range(max, None)`, `urandom_range(max, Some(min))`. |
| `srandom(seed)` | `srandom(seed)`, over the 32 bits of the `int`. |
| `get_randstate()`, `set_randstate(state)` | `get_randstate()`, `set_randstate(&state)`. |

### Algorithm, provenance and licence

The standard leaves the algorithm, the default seed and the form of a saved
state to the implementation, so the sequence below is iapyx's own. It is not
that of Icarus Verilog, Verilator or any other simulator, and a seed does not
reproduce their draws.

The algorithm is SplitMix64: G. L. Steele Jr., D. Lea and C. H. Flood, "Fast
splittable pseudorandom number generators", OOPSLA 2014. It is written here
from its definition. S. Vigna's C statement of the same definition,
dedicated to the public domain with a permissive fallback licence, fixes the
constants ([S33](sources.md)). The state is a 64-bit counter, which starts at
the 32-bit seed. A draw adds `0x9e3779b97f4a7c15` to the counter modulo 2⁶⁴,
mixes a copy `z` of it by

```text
z = (z ^ (z >> 30)) × 0xbf58476d1ce4e5b9   (mod 2⁶⁴)
z = (z ^ (z >> 27)) × 0x94d049bb133111eb   (mod 2⁶⁴)
z = z ^ (z >> 31)
```

and returns the top 32 bits. Only integer arithmetic is used, so every
platform gives the same sequence. It is not a cryptographic generator.

A saved state is the counter as 16 hexadecimal digits. `set_randstate`
refuses any other form and keeps the state it had. A later version of iapyx
may change the algorithm or the form, so a seed or a state is only promised
to replay on the same version.

### `$urandom_range` and bias

Reversed bounds are swapped. With `span = max − min + 1`, from 1 to 2³², let
`limit` be the largest multiple of `span` that is at most 2³². A draw at or
above `limit` is discarded and another is taken. The result is
`min + draw mod span`.

The accepted draws are 0 to `limit − 1`, a whole number of runs of `span`
consecutive integers, so each remainder has exactly `limit / span` of them.
No result is favoured, where a plain remainder of all 2³² draws would favour
the low results whenever `span` does not divide 2³². Fewer than half of the
draws are ever discarded. A call therefore takes at least one draw, also
when the bounds are equal, and sometimes more. Over the full range nothing
is discarded and the result is the draw itself.

### Seeding

A root seed seeds the initialization generator of every module, interface and
program instance and every package, `Generator::new(root_seed)`. It is the
default seed of §18.14.1. `spawn()` seeds a new generator with the next
32-bit draw of an existing one, which advances by that one draw:

| New generator | Spawned from |
| --- | --- |
| Static process | The initialization generator of its instance or package. |
| Object of a static declaration initializer | The same. |
| Dynamic process | The creating process. |
| Object made by `new` | The creating process. |

Children are therefore seeded in creation order, processes and objects from
one stream. A generator owns its state, so draws by one child do not move a
sibling, and creating a later child does not change an earlier one. Creating
one *before* another, or drawing in the parent between them, does change the
later seed. A child seed is 32 bits, so among very many children two can
receive the same seed and then the same stream.

### Pending kernel integration

No HDL call reaches these generators yet. The kernel must choose the root
seed, keep a generator for each context above, spawn in creation order, pick
the generator of the calling process or object, convert HDL arguments to 32
bits and convert `randstate` to and from a `string`. Constraint solving and
`randomize()` are separate work, as is the seedless `$random`.

### Verification

`cargo test -p iapyx --test urandom`, part of the workspace suite on both CI
architectures, compares fixed-seed draws, seeded restarts, range results and
spawned streams with numbers calculated from the definition above apart from
the Rust code. It also covers the range boundaries, state replay and the
independence of siblings. The frequency check takes 100000 draws from seed 1:
each of ten values must occur within 400 of 10000, and each third of a range
of 3 × 2³⁰ values within 600 of 33333, both over four standard deviations.
There is no differential test of the sequence, which the standard does not
fix.
