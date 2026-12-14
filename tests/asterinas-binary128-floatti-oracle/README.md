# Pinned i128/u128 → binary128

This is an isolated replay of the actual pinned C roots
`__floattitf(i128) -> f128` and `__floatuntitf(u128) -> f128` on
x86-64-none. Direct integer input consumes a pair of GPRs; the scalar
soft-float quad result returns as raw low/high limbs. The prior conversion
works in the opposite direction and does not substitute for this probe.

The independent C oracle detects the top bit by repeated shifts, computes
the retained 113-bit significand by quotient and remainder, and performs
round-to-nearest, ties-to-even with exponent carry. For signed inputs it
forms the magnitude using unsigned two's complement, including i128::MIN.
It tests 656,122 exact inputs for each root: targeted signed/unsigned
extremes, both signs near every power of two, all discarded residues at
every inexact exponent for even/odd/carry patterns, and deterministic
broad and range-biased samples. No host quad or floating operations are
present. A control corrupts the expected result at `2^113 + 1` and must
fail on the exact unsigned root; the positive driver is unchanged.

Run in the pinned Alpine scratch; paths must be fresh absolute outputs:

```sh
export RUST_LLD=/work/tc09/lib/rustlib/x86_64-unknown-linux-musl/bin/rust-lld
sh tests/asterinas-binary128-floatti-oracle/run.sh reference "$PINNED_LLVM_RLIB" "$REF_OUT"
bash tests/asterinas-binary128-floatti-oracle/emit-floatti.sh "$CAPTURE" "$OBJECT_OUT" "$FORGE_BACKEND"
sh tests/asterinas-binary128-floatti-oracle/run.sh candidate "$OBJECT_OUT/forge-quad-floatti-probe.o" "$NATIVE_OUT"
```

The two providers are never mixed, and each provider-free control must
fail for both exact roots. This does not qualify a compiler-builtins
archive, a guest boot, a release, or a change of default.

There are 31 acyclic typed nodes, 34 resolved direct call sites, one u128
`ctlz`, and one syntactic drop resolved to no-op drop glue. The actual
signed source passes the concrete zero-sized `u128_to_f128_bits` function
item to `signed`. Its generated `Fn::call` shim and direct local callee
are both in the manifest. The shared width-probe checker rejects
function pointers, other receiver items, and other Fn traits; normal
Forge shim lowering needs no changes. The separate LLVM link retains
27 bodies: 24 exact spellings, the two private wrapper aliases, and the
private Float::from_bits alias. The four extra typed core leaves are
not separate LLVM bodies.

The independent LLVM link contains exactly one builtin source path
(`conv.rs`) and seven 24-byte caller tuples: `33:9`, `43:19`,
`43:36`, `46:9`, `55:9`, `76:24`, and `76:48`. The native gate
requires those exact tuples and multiplicities (duplicates only for
`43:19` and `55:9`), correct local read-only layout, and one
offset-zero local path pointer per tuple. No arbitrary data is admitted.
A scratch source control reifies the receiver with
`u128_to_f128_bits as fn(u128) -> u128` under the original compiler argv;
the typed checker rejects the real function pointer and emits no object.

The emitted object has 27 native bodies and exactly the two hidden C
roots. The 30 E8/PLT32 local transfers reconcile to 29 typed pairs;
nine PC32 references point only to the admitted caller records, and
nine readonly pointers point only to the local source path. The 27
additional unwind references target only the object's own text. Both
separate static providers pass 1,312,244 results and reject the mutated
halfway expectation.
