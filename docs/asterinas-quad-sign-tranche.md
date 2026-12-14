# Pinned Asterinas binary128 sign-bit tranche

Source-only checkpoint on `71a4c151867a732007b8612180e4d121745a5048`. The pinned cloud workbench was unavailable, so no new rustc/native replay, ABI confirmation, or archive refusal is reported here. The existing ordinary min/max object is a separate qualified witness, not whole-archive admission.

## Remaining full-archive gate

The prior unscoped replay stopped on the intentional compiler-builtins helper guard at `cbrtf -> __addsf3`. That is a historical first refusal, not a fresh measurement at this commit. The earlier all-CGU read-only projection passed 19 helper roots / 337 reachable functions at `d9cabdc`; it did not publish an archive. The 16 native members, two metadata members and 288 stock weak exports still require one exact candidate archive and final-link provider verification.

When the pinned workbench is available, build the backend from this exact source with the existing trusted checker fingerprint; re-check `rustc -vV` for `5b7b37aefcb5b2fba3c2392bc9065b9e4602d494` and SHA-256 `f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c` of the captured OSDK argv. Keep original features, target and sysroot. Run the unchanged captured rustc invocation with an isolated output directory and `FORGE_NO_LLVM_FALLBACK=1`; capture stderr and enumerate outputs. Separately run the audit-only `FORGE_AUDIT_X86_NONE_BUILTINS=1` variant. Run the existing staged audit only after the exact trusted checker, solitary link output, pin, private scratch paths and modes are verified. Do not combine audit-only and scratch emission, alter the recursion guard, or treat a standalone proved helper as a replacement full CGU.

## Independent next tranche: `fabsf128` and `copysignf128`

At the exact pinned Rust revision, `compiler-builtins/src/math/mod.rs` (Git blob `03a564ca0e54334fd23a63c4f348b6a3ad55ab7b`) declares non-variadic C exports with respectively one and two source `f128` arguments plus direct `f128` return. Against the already qualified pinned direct scalar wire, this predicts RDI/RSI, optional RDX/RCX, return RAX/RDX, low limb first. Validate the actual concrete root `FnAbi` and mixed native reference before relying on this prediction; an aggregate or vector lookalike is not evidence.

Exact libm blobs beneath `library/compiler-builtins/libm/src/math`:

| File | Git blob |
| --- | --- |
| `fabs.rs` | `7344e21a18bde6ce6cf5662aa3fc824e4e6683a3` |
| `copysign.rs` | `591a87a940e2f9058f0d476f92bdabf68fbbc759` |
| `generic/fabs.rs` | `0adfa57d91b3362ff0d493c15790686692389a87` |
| `generic/copysign.rs` | `da9ce3878852103e68077a5479770ba36e349211` |
| `support/float_traits.rs` | `95645f36db3e2da58d37273efa3a5a0df9c7fd47` |

The generic functions only clear or transfer bit 127 via `Float::to_bits`/`from_bits`, with no arithmetic, canonicalization or helper implied by their source. Confirm this on actual instantiated MIR, not source inspection alone. Read-only typed inventory must bind both normalized roots, representation operations, constant mask and resolved callees; do not infer from `v128` or symbol spellings. First qualification should require no native imports, no assembly and an empty data/relocation allowlist unless actual evidence shows more. This tranche does not change `acos`, `sqrt`, general constant tables, or any default.

Check each root against the same no-libc integer oracle in separate pinned LLVM and Forge-only executables. A donor with different low limb and opposite sign must change only bit 127 of the first argument. Vary all 32,768 exponents, both signs for each operand, zero/one/all-ones/deterministic mantissas, signed zero, subnormal/normal boundaries, infinities, both signed sNaNs and qNaNs. Preserve NaN payload and signaling bit unchanged. Arithmetic-free sign tests must not use the ordinary min/max canonicalization expectation. A pure-integer split-limb model and full-width modulo/mask oracle agreed on 524,288 inputs during source review; no native call was made.

Require wrong sign slot and NaN-quieting mutants to fail, a missing or wrong-digest provider to refuse, an archive-native acyclic closure audit, and exact link map attribution to the selected object. With no compiler or runtime change in this checkpoint, all of those native gates remain open.

## Cloud replay receipts

A fresh cloud workbench later became available. At the same pinned compiler
and argv, the unchanged implementation produced the following outcomes:

| Run | First diagnostic | stderr SHA-256 |
| --- | --- | --- |
| Default, no fallback | CGU .00: `cbrtf -> __addsf3` rejected by the recursion guard | `29210e15ca96b0ff5c388cb526fe5c09026614ba98c1faabaaaaeb29a53c16f5` |
| Read-only graph projection | 19 helper roots / 337 reachable IR functions acyclic | `53fc407e2f3d4fad3ea4a8b40db1318c910dea7daabc39c838041ffaf1d93c0f` |
| Trusted staged native, no sign selector | CGU .13: `compiler_builtins::float::cmp::cmp::<f128>` unsupported freestanding ABI/values | `a8e89dcd468691980c081ab97e752cb5103feb8e241f57f37534538baef408e3` |

All three returned 1 and left only the stdout/stderr logs. The first two used
backend SHA-256 `8fa772ccf69a68300088d5fedd999227791342ea30e730b0ee46868b3acedfa9`.
The third used a backend with the read-only sign selector compiled in but
disabled, rebuilt with the BLAKE3 identity of the existing
trusted stack-probe checker, and pinned stack-probe admission. The staged
first reported native failure is not fixed by the ordinary comparison
object qualification. None is an emitted archive.

Reproduce in pinned Alpine with canonical original sysroot/capture:
read NUL-separated argv, verify its SHA and `rustc -vV`, replace only its
`--out-dir` argument with a fresh private child and `--emit=...` with
`--emit=link`, and append `-Clto=off` and the absolute
`-Zcodegen-backend=BACKEND`. Run with clean env, pinned `PATH` and
`LD_LIBRARY_PATH`, plus `FORGE_EXPERIMENTAL_X86_NONE=1` and
`FORGE_NO_LLVM_FALLBACK=1`. Select audit-only by
`FORGE_AUDIT_X86_NONE_BUILTINS=1`. Instead, for staged observation, use
`FORGE_SCRATCH_X86_NONE_BUILTINS=1`, a private canonical
`FORGE_BUILTINS_SCRATCH_ROOT`, the existing build-time-pinned checker at
`FORGE_BUILTINS_CHECKER` inside the root, and
`FORGE_ALLOW_PINNED_NOV09_PROBESTACK=1`. Never mix the modes.

## Scoped Forge sign witness

`emit-quad-add.sh CAPTURE NEW_OUT BACKEND sign-inventory` reports 16 typed
nodes, 19 resolved edges, no primitive floating operation and three CTFE
occurrences of the integer bit-127 mask. Both concrete C roots have direct
non-unwinding 16-byte-aligned quad arguments and return. `sign-object`
requires the exact source/typed manifests and produces only
`forge-quad-sign-probe.o`, with no imported functions, assembled input or
local data; internal code relocations are audited. `sign-missing-scope`
and `sign-conflict` reject without output.

Run `sh tests/asterinas-binary128-sign/run.sh MODE NEW_OUT RUST_LLD PROVIDER`
in pinned Alpine separately with `llvm` and the pinned archive, then with
`forge` and the exact isolated object. Both linked witnesses validate
524,288 encodings per root and reject the wrong donor slot, incorrectly
quieted signaling NaN, and missing-provider controls. The Forge mode pins
the file digest and verifies the direct provider in the link map. No SIMD
or dynamic interpreter appears. The existing archive-native checker
reports two roots and 16 functions for each provider independently.

- LLVM static witness: `3c4b697b91cc8190c1bea3e708d73f618f0dd893a64177c3c12a59315d3fc919`.
- Forge backend: `7da970f2a70408a5e06cd3b63d4b23f89cf2cfa319844df4515d29673283c35f`.
- Forge isolated object, repeat byte-identical:
  `2a5ba813ddd1f4f94c37fc74f306c8b7834f953773a48899b2674664b32d7568`.
- Forge-only static witness:
  `f28e7538bf24df0b7d732dc7d577d72077cef540ab77bbffb8c4b97a9808272d`.

This closes the two isolated sign-bit roots only, not a full archive or
a guest path.
