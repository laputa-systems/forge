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
