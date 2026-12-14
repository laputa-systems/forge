# Pinned binary128 → 128-bit integer saturation

This replay selects the actual compiler-builtins C roots
`__fixtfti(f128) -> i128` and `__fixunstfti(f128) -> u128`.
A single quad travels as low and high integer limbs on this pinned
x86-64-none target; unlike the i64/u64 probe, the result is a full
integer register pair, neither a quad result nor an indirect aggregate.

A separate freestanding C oracle extracts the IEEE exponent and restores
the 113-bit significand before scaling and truncating toward zero. It
handles both zero signs, both NaN signs, signed infinity, the unsigned
negative-input rule, and exact saturation. There are 524,522 inputs for
each root: both signs at every exponent boundary, one-hot NaN payloads,
closest representables around both full-width integer limits, and
deterministic full-bit and in-range samples. No C quad arithmetic or
host conversion participates.

Run in the pinned Alpine scratch; use fresh absolute output paths:

```sh
export RUST_LLD=/work/tc09/lib/rustlib/x86_64-unknown-linux-musl/bin/rust-lld
sh tests/asterinas-binary128-fixti-oracle/run.sh reference "$PINNED_LLVM_RLIB" "$REF_OUT"
bash tests/asterinas-binary128-fixti-oracle/emit-fixti.sh "$CAPTURE" "$OBJECT_OUT" "$FORGE_BACKEND"
sh tests/asterinas-binary128-fixti-oracle/run.sh candidate "$OBJECT_OUT/forge-quad-fixti-probe.o" "$NATIVE_OUT"
```

The two links never mix providers. The provider-free link must fail with
both exact unresolved roots. The candidate must be an isolated ELF
object, and its static executable may have no unresolved imports,
interpreter, or floating-point/SIMD register instructions. This is no
archive, guest qualification, release, or change of default.

The pinned direct-call graph has 44 typed instances, 66 MIR call sites,
and is acyclic. Four drops resolve to no-op glue on closure locals.
The exact two integer-log panic sites retain the compiler-builtins
local-trap behavior, and the two intrinsics are `ctlz_nonzero` on i128/u128.
The independently linked LLVM symbol inventory accounts for 40 native
bodies: 36 exact spellings, two private C wrapper aliases, and two f128
Float-method aliases; another four typed leaves are not retained there.

The independent LLVM readonly contributions contain both exact source
paths, seven `conv.rs` locations, and `int_traits.rs:303:1`. Unlike i64/u64,
the larger-width conversion takes the wider generic arm and retains
`conv.rs:403:13` in LLVM; the position on the other arm is `405:42`.

The Forge O0 object has 42 native bodies, two hidden C exports,
60 direct local call relocations across 52 typed pairs, 21 executable
references to caller locations, 21 pointers from locations to their
local paths, and 42 unwind relocations to its own text. Its two retained
`405:42` references lie in the cold narrower arm: both native bodies
load the literal 128 and compare with 128 before a `jb` to that arm.
Exact path, tuple multiplicity, layout, and in-object relocation topology
are checked before writing the isolated object.
