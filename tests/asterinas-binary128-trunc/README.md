# Pinned truncf128 and Rust FpResult witness

On x86-64 Linux, pass the exact Nov 9 OSDK LLVM compiler-builtins archive
(not a stock rlib), its matching pinned rust-lld, and a fresh output path:

    sh run.sh /absolute/llvm-builtins.rlib /absolute/rust-lld /absolute/new-output

A musl host runs the supplied linker directly. A non-musl host can set
RUST_LLD_LAUNCH to an absolute adapter that loads the same pinned linker.
The default run proves only the LLVM reference, not a Forge provider.

The two exact entry points are the weak public C export truncf128 (reference
CGU .04, input RDI/RSI and return RAX/RDX) and Rust
generic::trunc::trunc_status::<f128> (.06, hidden result RDI, input RSI/RDX).
The reference's DWARF pins a 32-byte, 16-aligned result, payload at +0 and
one-byte status at +16. The runner checks these real entries across
393,216 encodings: every exponent, both signs, and six fraction patterns.
An independent integer oracle checks the result bits and status (OK or
INEXACT), not padding. Exterior redzones, packed-status and swapped-limb
negatives, and a provider-absent link prevent an accidental pass.

For an independently audited candidate, set FORGE_OBJECT,
FORGE_OBJECT_SHA256, and FORGE_TRUNC_STATUS (the exact emitted internal
symbol). Supply an absolute object path. The candidate link has no LLVM
archive input; the pinned archive in this invocation is reference data
only. This does not authorize codegen, qualify any broader aggregate ABI,
or prove full archive emission.

The intended first Forge closure is the real weak root and its Rust status
helper. It uses integer bit extraction, masks and shifts, scalar quad
transport, and exact construction and access of this one FpResult type.
Check actual typed identities, projections, outgoing calls and constant
ownership before emitting. Ceil/floor status siblings are the next bounded
extensions after this layout passes. Do not couple this gate to FMA,
sqrt, complex arithmetic or unrelated conversion closures.

On the exact captured OSDK invocation, the no-emission diagnostics are
replayable in the pinned Alpine workbench:

    bash tests/asterinas-binary128-add-oracle/emit-quad-add.sh CAPTURE NEW_OUTPUT DIAGNOSTIC_BACKEND trunc-inventory

The captured closure is 21 typed nodes, 22 resolved direct call sites and
16 constant/caller-location records. The real concrete status instance
reports direct f128 input and indirect FpResult<f128> return, with the
same layout the independent oracle observed. This mode always stops
before emitting an object. A future candidate must freeze those typed
rows, reconcile actual read-only native constants and their ownership,
and pass this fixture while supplying both the actual public and status
roots with no alternate provider.

Use trunc-object in the same capture runner to produce the isolated
Forge provider. The pinned native gate requires the exact 21-node typed
closure and 16 CTFE/caller-location records, exact truncation source files,
and six reviewed native read-only data rows: two location path literals
and float_traits.rs 186:24, 186:9, 191:9 plus generic/trunc.rs 22:9.
An empty native data manifest refused without emitting an object.
The candidate exports exactly the public root and the distinct hidden
status witness, without unresolved symbols. Existing archive code/data
audit reports two roots and 21 reachable functions for a test wrapper
archive; the actual candidate remains one object, not a sysroot archive.

Pinned Alpine replay: Forge object SHA-256
6b6a2ea6e8db73724c2d3806d8c44eed39e56a22f4ed3ea059455324a12aefb0,
isolated Forge-only oracle ELF
d982c41238b18c5b866448aa0addda76e1383621ee5a386afbeb550c21f3c1ca,
LLVM reference ELF
cbe4d60c2746c0a5265357239225adc70e028845baf6d3a0fc36256eb55895c7.
Both passed all 393,216 encodings per root and all three negative
controls. The Forge link did not receive the LLVM archive. No change to
default quad handling, all-CGU admission, or guest link.

## Exact ceil/floor LLVM references

Pass ceil or floor as the fourth argument to the same runner. Their
weak public entry points are in .07/.01 respectively, and their exact
private Rust status bodies in .08/.05. For each operation the independent
integer oracle checks both entry points on the same 393,216 encodings,
with directional rounding of the value and exact OK/INEXACT status.
Separate packed-status, swapped-limb, and missing-provider controls must
fail for each. The LLVM archive supplies the reference, not a Forge
provider. No native Forge ceil/floor result is claimed by this fixture.

A no-emission frontend diagnostic captured 27 nodes / 34 direct sites /
31 typed data rows for ceil and 25 / 33 / 26 for floor. Each concrete
status instance agreed with the exact ABI: a direct scalar quad input,
an indirect 32-byte align-16 return, quad payload at +0, and status byte
at +16. Native Forge emission still needs separate reviewed source and
data ownership manifests, plus both results on the provider-only runner.

### Isolated Forge ceil/floor object replay

In the pinned Alpine replay environment, use
`../asterinas-binary128-add-oracle/emit-quad-add.sh CAPTURE NEW_OUT BACKEND ceil-object`
and then `floor-object` in a distinct output directory. The companion
`ceil-inventory` and `floor-inventory` modes emit typed/CTFE receipts only.
Each object has only the public root and hidden status witness as exports.
Use `nm --defined-only` for the hidden status symbol and pass that as
`FORGE_TRUNC_STATUS`, with the exact object's path and digest passed as
`FORGE_OBJECT` and `FORGE_OBJECT_SHA256`, to `run.sh` with the matching
`ceil` or `floor` argument. The pinned LLVM archive is then read only for
layout metadata; it is not supplied to the Forge link.

Each native candidate passed 393,216 encodings through the named public
and exact hidden-sret roots. Wrong status byte and swapped limb controls
returned 24 and 23; missing provider failed the link. Independently, the
existing archive-native checker passed two roots and 27 (ceil) or 25
(floor) reachable native functions in single-object test archives. This is
not a complete runtime-archive or guest-boot qualification.

Only the exact typed closures and their local read-only data are admitted.
Besides the independently decoded LLVM caller paths, both Forge variants
materialize the pinned core `src/num/f128.rs:402:27` sign-mask caller
location. Its exact source content, flat path bytes and 24-byte record are
checked; this is not an external core/alloc link dependency. An earlier
build without those two ownership rows was rejected in both cases without
emitting an object. Replaying trunc produced its previously qualified
byte-identical object.

## Nearest-even rint / roundeven reference

Pass `rint` as the fourth argument to `run.sh`. In the pinned LLVM
reference, `rintf128` and the hidden `rint_status::<f128>` are in .13 and
the public `roundevenf128` entry is in .06. This is the reference
archive's placement, not the original typed placement observed by Forge.
The same exact 32-byte, 16-aligned hidden result layout applies.

The integer oracle checks 395,220 encodings at each of those three real
entries. It covers every exponent and both signs, ties with even and odd
retained integers, encodings immediately adjacent to ties, and carry to
the next exponent. It preserves signed zero and the incoming NaN payload,
and expects INEXACT for NaNs because the actual status computation uses
floating equality. It does not model changing the hardware rounding
mode, exceptions, or padding bytes. Wrong rounding parity, status-byte
offset, swapped limbs, and missing-provider controls fail independently.

The exact reference ELF has SHA-256
`90629e3a354ccb0b2c899a2a0c04a5319f26e6ae49f7927ef8e02b52e3729c53`.
This proves the reference and the oracle, not a native Forge rounding
object, whole archive, or Asterinas guest. The existing trunc, ceil, and
floor reference ELFs are unchanged.
