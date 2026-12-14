# Pinned binary128 comparison cohort

The pinned November 9 x86-64 freestanding compiler exports seven comparison
roots: `__eqtf2`, `__getf2`, `__gttf2`, `__letf2`, `__lttf2`, `__netf2`,
and `__unordtf2`. Each accepts two direct f128 values in the established
two-limb wire and returns one direct signed 64-bit word. The `ge`/`gt`
roots return -1 on unordered, the `eq`/`ne`/`le`/`lt` roots return +1 on
unordered, and `unord` returns a Boolean integer.

The independent C oracle compares split unsigned IEEE magnitudes and
handles signs, signed zero and NaN explicitly. It checks every root on
460,304 operand pairs (3,222,128 results): both signs for edge and
all normal exponent boundaries; ±0 equality, subnormals, normal and finite
limits, infinities; every one-hot NaN payload of either sign and operand
position; and fixed-seed random values in both orders. No host f128,
libc, LLVM fallback, or provider is used by the oracle itself. This is not
a claim about floating-point exception flags or an exhaustive proof.

Run the checksum-pinned LLVM reference in its own static link:

```sh
RUST_LLD=/absolute/pinned/rust-lld sh /source/run.sh reference \
  /absolute/pinned-reference-builtins.rlib /absolute/new-llvm-output
```

All seven providers were traced to the exact LLVM archive and passed.
The no-provider control fails with all seven unresolved and leaves no ELF.
The linked LLVM closure contains 28 functions and two caller-location records
at `cmp.rs:76:20` and `cmp.rs:125:20`, each a read-only, aligned, 24-byte
record referencing the same 92-byte source slice. These restrictions
are independently checked against the Forge input. No archive, generated
binary, or vectors are included in this fixture.

## Isolated Forge replay

Build Forge for the pinned Nov 9 musl rustc. In the exact captured OSDK
scratch paths, emit and run the audited comparison cohort:

```sh
bash /source/emit-cmp.sh /work/builtins-osdk-trace.L2cwgi/captured \
  /absolute/new-object-output /absolute/new-forge-backend.so
RUST_LLD=/absolute/pinned/rust-lld sh /source/run.sh candidate \
  /absolute/new-object-output/forge-quad-cmp-probe.o /absolute/new-forge-output
```

This dedicated opt-in checks the whole acyclic 79-row typed manifest:
32 concrete functions and 47 direct call sites, with no intrinsics.
The reference's 28 native functions reconcile with 20 exact spellings
and eight identity-checked private wrappers. Four additional core
comparison methods inline locally. All seven public C roots are tested
against their actual signed word-sized return ABI.

The Forge object has 28 native function definitions (seven hidden global
roots, 21 local helpers), with 40 native direct calls attributable to
34 reviewed typed edges and two local code-to-location references.
Both location data objects point to the single exact source path.
The output has no unresolved symbols or unrelated global providers.
The independently linked LLVM and Forge executables both pass the same
3,222,128 integer-oracle results without co-linking providers. Clean replay
reproduces the Forge object SHA-256
`8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5`.
The previously verified Add and Mul probe object bytes do not change.

This does not qualify a full compiler-builtins archive, a guest link,
other architectures, or the default Forge backend.

### Whole-archive native frontier

`run-native-frontier.sh CAPTURE BACKEND CHECKER NEW_SCRATCH_ROOT` runs
the original 16-unit input on the exact Nov 9 backend. Trusted scratch
admission and the audited comparator graph run first. Then each prelegalized
Rust unit enters the native optimizer/code generator with its ordinary inline
policy, in original CGU order. The diagnostic prints the first error per CGU
instead of letting the worker scheduler pick the first archive error.

The replay requires two identical ordered receipts. Running the diagnostic
without trusted scratch, or with a changed CGU partition, must refuse before
the census. This mode returns an error even if every Rust CGU succeeds:
it does not assemble the stack probe, emit native Rust object files, build
an archive, audit relocations, or qualify any execution.

On the current merged-source checkpoint the 16 CGUs all have a first native
blocker. Existing isolated proofs cover several of those families, but their
exact adapters are not installed on the full archive path.

| Original CGU | First unsupported binary128 function or group |
| --- | --- |
| .00–.03 | fma_round, truncf128, ceilf128, add |
| .04–.07 | narrow to f16, fabs, signed int-to-float, fmaximum_num |
| .08–.11 | sqrt_round, widen from f16, fminimum_num, roundf128 |
| .12–.15 | ilogb, mul, div, pow |

The receipt lists one failure per CGU, not every missing function. Bring the
verified owner/edge routes into the original lowering path first (start with
the .14 Div worker and its original callers), then rerun this census for the
next failures. Do not fill gaps by injecting the private test-link objects
or relaxing the ABI and helper recursion guards.

The opt-in Div frontier runs the same original CGUs with the audited `.06`
weak `__divtf3` and the original hidden wrapper and local worker in `.14`.
It reuses the pinned source, seven helper edges and 13 exact bit projections.
Before and after prelegalization, the original three definitions and their
two integer-lane calls must have the reviewed signatures and ownership.
No privately linked witness object is substituted.

The exact stock `.12` core primitive still has a vector-ABI import to the
staged weak provider. The diagnostic records that mismatch, skips native
codegen of that entire CGU, and stays in the no-output mode. Integrating the
independently verified primitive requires switching its five inbound sites
in the original caller bodies. A candidate cannot use this diagnostic to
emit an archive with a mixed ABI.

With Div routed, `.14` reaches `__rust_multc3` instead of refusing the Div
worker. The other 14 CGU rows stay byte-for-byte unchanged; only the `.12`
deferral and `.14` advance may differ from the unmodified diagnostic.
