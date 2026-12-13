# Pinned Asterinas binary16 ↔ binary128 providers

This opt-in lane covers only the real pinned Nov 9 compiler-builtins
`__extendhftf2` and `__trunctfhf2`, one scratch output root per invocation.
It does not build an archive, boot a guest, or change a default.

- Run `emit.sh CAPTURE NEW_OUT PINNED_FORGE_PLUGIN ROOT` to audit the exact
  OSDK capture. Add `--native` to request the gated Forge object, or
  `--source-negative` to exercise the canonical source refusal.
- Run `run.sh ROOT FORGE_OBJECT PINNED_RUST_LLD NEW_OUT` on Linux x86-64.
  Only startup, the independent integer oracle and the exact Forge
  provider link in the candidate.
- Run `python3 audit-data.py ROOT PINNED_LLVM_REFERENCE_RLIB FORGE_OBJECT`
  to compare caller/diagnostic storage to the pinned reference. The LLVM
  reference is never linked in the candidate.

The direct non-unwinding C slots are Rust `f16` (size/alignment 2/2) and
`f128` (16/16), lowered to the bare-metal integer carriers. Widen checks
all 65,536 half encodings, preserving signed zero and NaN bits. Narrow
checks 585,024 encodings: both signs of each exact finite half and five
binary128 values around each rounding midpoint, all upper NaN payloads
with or without a low sticky bit, and raw and edge-biased deterministic
samples. It directly rounds an integer significand in destination units.
Both wrong-oracle and missing-provider controls must fail.

The sealed typed graph has 32/43 MIR instances for widen/narrow and one
upstream non-returning panic boundary per root. The reference data audit
expects 39/68 reachable sections respectively. Forge preserves one extra
identity-equal `trunc.rs:23:22` location relative to the LLVM narrow object.

## Clean replay result

The sealed Nov 9 backend built from the first checkpoint on this branch
(`0f81ec08a0b273db71a2c0a14eec8c530171b638`) with SHA-256
`514d61f822b8ac493a257af72879f7cab7bbbacb18ae689894d4656901902644`.
Its clean replay matched the earlier isolated objects and witness ELFs
byte for byte.

| Root | Object SHA-256 | Static oracle ELF SHA-256 |
| --- | --- | --- |
| `__extendhftf2` | `c01c2d4d0a8ea542c3ab159b3ecd4778456e592760b4853d7d2f2b51c3e4d0ae` | `6270f854156855aca6157a8ca313835071c706a71d2689220bdaf702407140de` |
| `__trunctfhf2` | `57e3b7d00ced7d52241c4d6a712b29cbbcf30f9c1aca215faedc8a1f97b2027b` | `4b4bc6e493db8345c32897eaabdf08f04ebdd185898b995cd4c12b7641304e1a` |

Both comparison sets passed. Both omitted-provider links were rejected;
wrong NaN and tie-even controls exited 11 and 13 respectively. The
canonical source guard refused a byte-identical relocated source before
emission. The separate exact LLVM archive passed the same integer
oracle. Static data audits matched source paths, caller coordinates,
diagnostics and expected multiplicities on both roots. This is isolated
provider verification, not production archive, guest, or KVM evidence.
