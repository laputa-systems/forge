# Pinned binary128 → 64-bit integer saturation

The native C ABI roots are `__fixtfdi(f128) -> i64` and
`__fixunstfdi(f128) -> u64`. The test passes one scalar quad as low/high
integer limbs in the pinned x86-64-none ABI, and reads an ordinary return
word. No decimal-to-float conversion, native floating point, libc, or
fallback provider participates.

The independent integer oracle decodes the IEEE sign, exponent, and
113-bit significand, truncates the magnitude toward zero, then applies
the signed or unsigned range. In particular, both NaN signs yield zero;
negative unsigned inputs yield zero; infinities saturate. It tests
524,534 exact inputs (1,049,068 results): both signs of every exponent
boundary, both zeros, all one-hot NaN payloads, exact +/-1 around both
limits, full-bit random samples, and random in-range integer boundaries.

Inside the pinned Alpine scratch (`/work` is the exact captured
toolchain/work directory; output paths must be new absolute directories):

```sh
export RUST_LLD=/work/tc09/lib/rustlib/x86_64-unknown-linux-musl/bin/rust-lld
sh tests/asterinas-binary128-fix-oracle/run.sh reference "$PINNED_LLVM_RLIB" "$REF_OUT"
bash tests/asterinas-binary128-fix-oracle/emit-fix.sh "$CAPTURE" "$OBJECT_OUT" "$FORGE_BACKEND"
sh tests/asterinas-binary128-fix-oracle/run.sh candidate "$OBJECT_OUT/forge-quad-fix-probe.o" "$NATIVE_OUT"
```

The reference archive and the candidate object are never present in the
same link. A provider-free negative must name both unresolved entry
points. Candidate linking admits no interpreter or unresolved symbols,
and the executable has no floating-point or SIMD register instructions.
This is an isolated scratch proof; it is not an archive admission rule,
guest boot evidence, a release, or a default.

## Exact closure and provenance

The Nov 9 OSDK replay checks the original argv, compiler commit, conversion
source, and integer/float trait source checksums. There are 46 acyclic typed
instances and 66 resolved MIR call sites. The independent LLVM-only map
retains 42 native bodies: 38 spellings match directly, the two private C
wrappers and two f128 Float trait methods are checked by typed identity,
and four primitive/trait leaves need no separate native definition.
The manifest also records two integer `ctlz_nonzero` sites, four resolved
no-op drops of closure locals (no destructor call), and two terminal calls
to the pinned upstream integer-log panic (existing compiler-builtins local
trap behavior, not an external call).

The only admitted constant data are the two independently read LLVM paths
(`conv.rs` and `int_traits.rs`) and 21 readonly 24-byte caller-location
allocations in the pre-optimization Forge module. The exact multiset covers
the eight independently derived LLVM tuples and four allocations at
`conv.rs:403:13`, from the wider-destination generic arm that is unreachable
for 64-bit outputs from a 128-bit input. Every allocation must carry its
exact file length, line and column, plus one local offset-zero pointer to
the corresponding path. No other data, assembly, or imports are admitted.

The emitted O0 object retains the wider-destination arm, but both actual
signed/unsigned bodies load 64, compare with 128, and unconditionally
take the unsigned-below direction for this fixed comparison. All four
`403:13` references are in the bypassed ranges. The native object has 44
functions, only the two named hidden C exports, 60 local direct calls
across 56 typed edge pairs, 21 executable-to-location references, and 21
location-to-local-path relocations. Its separate unwind relocations target
only its own text. No compiler-builtins archive is produced.
