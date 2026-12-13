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
