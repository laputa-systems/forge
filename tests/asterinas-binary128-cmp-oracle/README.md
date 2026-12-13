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
