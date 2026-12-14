# Pinned binary128 multiplication proof

`generate.py` builds a 140,826-case independent integer oracle. It decodes
finite inputs into exact integer significands and powers of two, multiplies
the integers and rounds once, ties-to-even. Inputs cover every finite
normal exponent, signed zeros, subnormals, midway/adjacent products,
finite overflow, infinities and NaN signs/payloads. This is not a proof
of other rounding modes, FP flags or exhaustive operand pairs.

Generate vectors in a scratch directory, then use the pinned Alpine
rust-lld to link the reference separately:

```sh
python3 /source/generate.py
RUST_LLD=/absolute/pinned/rust-lld sh /source/run.sh reference \
  /absolute/pinned-reference-builtins.rlib /absolute/vectors.bin /absolute/new-llvm-output
```

This exact link traces the original public `__multf3` to member .01 of
the pinned checksum-verified LLVM archive. It reaches the actual generic
multiply body through its private C wrapper, with separate
`widen_mul` → `zero_widen_mul` and `u256::lo_hi` paths, plus the existing
Normalize call sites. The LLVM executable passed all cases. No-provider
must fail at exactly `__multf3`, with no linked executable. No archive,
binary, or generated vector file is committed.

## Isolated Forge candidate

Build this same source with the pinned Nov 9 musl rustc and replay the
original OSDK invocation in the Alpine paths:

```sh
bash /source/emit-mul.sh /work/builtins-osdk-trace.L2cwgi/captured \
  /absolute/new-object-output /absolute/new-forge-backend.so
RUST_LLD=/absolute/pinned/rust-lld sh /source/run.sh candidate \
  /absolute/new-object-output/forge-quad-mul-probe.o /absolute/vectors.bin \
  /absolute/new-forge-output
```

Only exact Mul diagnostic + Mul object switches can emit the new scratch
object. The pinned typed graph has 43 ordinary nodes, 104 direct MIR call
sites and one `ctlz::<u128>` intrinsic; it is acyclic. Of the 34 independent
LLVM native functions, 31 match exact symbol spellings and three resolve to
the known compiler-local C or Float wrappers by concrete identity. Nine
additional core methods inline in the Forge candidate. This includes the
actual widening integer implementation and 32-byte indirect u256 returns,
not replacements driven by symbol spelling.

The pre-emission data gate verifies 24 exact LLVM caller line/column tuples,
each a local, read-only, 24-byte align-8 object with an offset-zero pointer
to the same exact 92-byte source slice (followed by a stored NUL). The final
object has 34 defined functions and the sole global hidden `__multf3` root,
75 direct-call code relocations attributable to 33 typed caller/callee pairs,
24 local text-to-location relocations and 24 local pointers to the filename.
No unresolved function, external data, assembly shim, LLVM object or separate
integer provider is linked into the candidate.

The clean Forge replay preserves the original Add proof and reproduces
the Mul object SHA-256
`2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3`.
The Forge-only static ELF passed the same 140,826 cases and failed its
missing-provider negative. This is one pinned isolated root. It confers no
whole compiler-builtins, guest-link or default Forge qualification.
