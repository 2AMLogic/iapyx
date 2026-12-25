# kernel-exec-proto

The measured prototype behind the execution-strategy comparison in
[`docs/kernel.md`](../../docs/kernel.md#5-execution-strategy). It is not
engine code and it is not part of the `iapyx` library.

One generated design runs on one scheduler through three back ends, so
that start-up time and run speed can be compared on equal terms:

| back end | feature | what it is |
|---|---|---|
| interpreter | always | register-based bytecode with a jump-table dispatch |
| JIT | `jit` | each process compiled to native code with Cranelift |
| AOT | `aot` | each process emitted as C, compiled with `cc -O2`, loaded with `dlopen` |

The values are the two bit-planes of `docs/kernel.md` §1, with one lane
or 64 lanes. A bit-at-a-time scalar model (`src/model.rs`) is the
reference that every back end is checked against.

## Build and test

```
cargo test -p kernel-exec-proto
cargo test -p kernel-exec-proto --all-features
```

The `aot` tests need a C compiler on `PATH` (override with `CC`).

## Run the current benchmark

```
cargo run --locked --release -p kernel-exec-proto --features jit,aot --bin bench -- \
  --processes 64,512 --lanes 1,64 --evals 4000000 --repeats 1
cargo run --locked --release -p kernel-exec-proto --features jit,aot --bin bench -- \
  --processes 4096 --lanes 1 --evals 6000000 --repeats 1
```

The historical timing table in [kernel.md §5.2](../../docs/kernel.md#52-conditions-of-the-measurement)
has a pinned revision and locked reproduction commands. These commands
measure the current corrected prototype, including full engine
construction and initial-state ingestion in the build time.

`--processes` is the number of clocked processes (a multiple of 4, at most
52428, because variable indices are 16 bits wide); the
design adds one combinational process per four. `--evals` is the target
number of process evaluations per run. `--repeats` takes the median build
time and the fastest run. At 64 lanes the C compiler dominates: each
`--processes 512` cell takes about three minutes, so start small.

## Licences

`cranelift-*` 0.138 is `Apache-2.0 WITH LLVM-exception`; `libloading` 0.9
is ISC. Both are optional dependencies and are only compiled when their
feature is on.
