# Experimental x86-64 freestanding backend

This is an opt-in codegen experiment for Asterinas, not support for building or
booting a full kernel yet. It accepts the Rust target spelling
`x86_64-unknown-none` and the compiler's internal ELF spelling
`x86_64-unknown-none-elf`, not arbitrary targets with no operating system.

Use the matching fleet rustc (`nightly-2026-11-09`) and a plugin built for
that rustc. Select the plugin via `-Zcodegen-backend=/absolute/path/to/backend.so`
with `FORGE_EXPERIMENTAL_X86_NONE=1`. The first integration uses direct rustc
selection, not the Cargo wrapper. Static relocations are required. The scalar
lane bypasses Forge's optimizing pipeline and rejects hosted TLS, hosted
allocator hooks, PGO, deferred native code, and vector ABI inputs. Scalar
f32/f64 sign/transport uses integer bit carriers. Add/sub/mul/div call the
matching guest compiler-builtins `__{add,sub,mul,div}{sf,df}3` symbols; there
is no hosted math library or implicit LLVM fallback. The final guest link
must supply those definitions. Forge refuses to generate these calls while
compiling compiler-builtins or an IR module defining the helpers, rather than
emitting a potentially recursive runtime helper. Integer-to-float casts up
through 64-bit integers use the same ABI, extending 8/16-bit inputs to signed
or unsigned 32 bits before the call. The width casts f32→f64 and f64→f32 call
`__extendsfdf2` and `__truncdfsf2`. The existing direct i128 conversion path is
unchanged; float-to-integer saturation remains unsupported. Comparisons, min,
max and sign copying use integer bits. Inline copies, fills and stack-to-stack
moves use integer registers;
overlap-safe moves call the freestanding memmove symbol. It uses the existing
frame emitter, which moves rsp before using stack slots. Handwritten assembly
uses the pinned rustc integrated assembler by default, not LLVM Rust codegen.
An explicit target C compiler can override it.

Regression witnesses: `cargo test -p forge --test targets` with and without
`FORGE_EXPERIMENTAL_X86_NONE=1`; `tests/run_x86_none.sh` (run by CI), which
drives the plugin through rustc on a small freestanding crate, refused with the
documented message and no LLVM fallback unless the variable is set, compiled by
Forge and run against the LLVM-built object when it is; and the paired [Asterinas PVH witness](
https://github.com/laputa-systems/asterinas/blob/review/forge-pvh-preflight/test/qualification/forge-pvh-probe.sh).
The latter checks the actual Xen note and linker script plus native execution
of a small atomic/assembly function. It does not establish kernel boot,
all ABI cases, or compatibility of a release image.

For diagnosis only, `FORGE_AUDIT_X86_NONE_BUILTINS=1` collects the pinned
compiler-builtins' CGUs and overlays the guest arithmetic/cast helper edges.
It checks the reachable IR call graph across CGUs and refuses ambiguous,
missing, assembly-only or indirect dependencies. It exits without emitting
the compiler-builtins object even if the graph is acyclic. This is not a
codegen admission mode or machine-code relocation proof.

### Compiler-builtins scratch publication experiment

The diagnostic audits the same in-memory Rust CGUs an eventual scratch
codegen path would use. The diagnostic still exits before emitting native
code. No compiler entry point installs the audited CGUs or selects the
scratch archive builder in this branch.

The separate archive builder requires the exact admitted Rust object paths
and the two inert Rust metadata members. It stages the complete archive,
runs the pinned independent native audit for the 18 helper roots, checks
that the bytes did not change, and publishes without replacing an existing
file. An unrecognized member, nested archive, failed checker, or existing
destination refuses publication. The staging primitive passed three unit
tests and a scratch replay using the real Nov 9 LLVM reference archive:
18 roots and 24 reachable functions accepted; an unknown root refused;
and a pre-existing output remained byte-identical.

The pinned direct-rustc diagnostic replay now uses captured Asterinas OSDK
vmm-direct/PVH build arguments from `ffd189aad0` (November 9 Rust), with
the explicit Forge backend and a sole scratch link output. It found 15
helper roots and 287 reachable IR functions without cycles, then refused
before native emission; no output archive was written. The earlier
standalone build-std diagnostic reached 280 functions; it was a different
build input, not the OSDK graph.

Separately, the pinned LLD map, trace, and final ELF GOT readback identified
the exact provider for all eight arithmetic helpers in a Forge fixture
using the LLVM-built reference archive. A synthetic strong override was
rejected by provider provenance even though its GOT also resolved cleanly.

Next: admit only the proved IR in an isolated replay and audit the complete
Forge-produced archive before publication. A later guest link must prove
its own prevailing weak providers and branch/GOT closure. Neither the
LLVM reference archive nor a boot that discards the float helpers qualifies
the final Forge-native link.

The integrated scratch candidate `92c3e643` was compiled and replayed
directly with the exact pinned OSDK crate inputs. A substituted checker
and an existing output were rejected; the existing bytes were preserved.
The trusted checker run stopped before emission because the pinned CGUs
include assembly. The ordinary no-experiment run stopped at unsupported
freestanding `f16`. No new runtime archive was published.

A separate [stack-probe checker](https://github.com/laputa-systems/forge/commit/83c6fba84dc5702f3ba308e7c2ad41f6d995f6a2)
verifies the exact one-function assembler artifact and unwind relocation.
The pinned integrated assembler reproduces its 57 bytes without using
an LLVM-built object as input. The two booted witnesses did not retain
this symbol. This is a standalone verifier, not general assembly
admission, and does not clear the wider floating-point or final-link
gates.

An exact pinned scratch replay with the opt-in stack-probe admission
accepted the assembly inventory and advanced to a separate refusal:
`libm_math::cbrtf::cbrtf` could not prove the ABI or unwind contract for
`__addsf3`. It emitted no archive. The probe object's independent
verifier still applies before any eventual publication; the scratch
option changes neither default mode nor general assembly admission.

Record rustc's existing non-unwind fact for local function definitions in
the pinned scratch mode even when unwind codegen is disabled. The facade
still compares exact carrier ABI, extension and unwind contracts. Eight
targeted tests passed, and the exact OSDK replay advanced past that proof
to unsupported `f16` without emitting a runtime archive. No target
feature or compiler default changed.

### Binary128 ABI checkpoint (not enabled)

The pinned November 9 OSDK scratch replay clears the all-CGU binary16
helper audit and reaches native code generation. It stops at
`compiler_builtins::float::add::add::<f128>` in CGU 03 and publishes no
runtime archive. Scalar `f128` currently reaches Forge as `v128`; equal
width does not imply an equal ABI.

- Pinned LLVM x86-64-none passes scalar `f128` as two ordered 64-bit
  integer lanes and returns them in RAX/RDX. After five preceding
  integer lanes, the low half goes in R9, the high half at entry RSP+8,
  and the following scalar at RSP+16.
- After seven leading u64s, the first spill is at RSP+8, the binary128
  stack halves at RSP+16/+24, and the trailing u64 at RSP+32. The argument
  words do not add 16-byte padding; the scalar's in-memory alignment
  remains 16 bytes.
- Existing `i128` keeps an atomic, 16-byte-aligned stack slot if the
  remaining registers cannot hold both halves. At one register left it
  leaves R9 for the following scalar; with a prior stack spill it pads
  before the pair. Genuine 128-bit SIMD still requires SSE; it cannot
  be reclassified as a soft-float scalar. The disconnected classifier
  test records these differences without enabling binary128.

Preserve provenance at the rustc scalar `Float::F128` and direct
`FnAbi` boundaries, not at a width-based `v128` or generic cast
boundary. The next transport-only trial may use two explicit i64 ABI
lanes and an internal integer bit carrier, without changing generic
i128 or vector placement. Whitelist identity, bit transport, and direct
calls between proved scalar signatures; refuse numeric casts, arithmetic,
intrinsics, variadics, and unproved aggregate or indirect forms before
Rust type information is lost. Verify caller and callee in both
LLVM–Forge directions, including split and odd-stack cases, and require
negative cast, aggregate, and vector controls. This is an ABI diagnosis,
not binary128 arithmetic, a Forge-built sysroot, or a default change.

### Pinned binary128 add provider: next gate

The Nov 9 LLVM reference (`5b7b37aefcb5`, compiler-builtins archive SHA-256
`dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a`) supplies weak `__addtf3` (CGU .11), which calls the
compiler-builtins C implementation (CGU .03), then the Rust instance
`compiler_builtins::float::add::add::<f128>` in .03. The concrete
`<f128 as Float>` instances `to_bits`, `from_bits`, and `normalize` are
imported from .04. The pinned archive-only graph accepted 30 functions
reachable from the one root; it did not verify a final linker provider.
The pinned LLVM provider passed 108,143 raw operand pairs. No Forge-built
quad add provider was linked or tested.

The type boundary is explicit: only direct source-typed `f128` uses the
ordered two-word wire; `u128` keeps the ordinary I128 ABI. Only the exact
unprojected scalar `f128`/`u128` bit transmute is qualified in the
[isolated scratch witness](../tests/asterinas-binary128-wire/README.md).
The integer-only `normalize(u128) -> (i32, u128)` worked in normal Forge with
quad scratch flags off: 15,925 mixed native checks also exercised the actual
pinned .04 implementation. The 16-aligned 32-byte result uses a hidden
pointer before the input limbs, with fields at +0 and +16; redzones and the
12 padding bytes were untouched in this fixture. Rust does not guarantee
the observed padding behavior. This does not qualify aggregate quad ABI.

Next, isolate these exact monomorphized instances by pinned source identity,
DefId and substitutions before selecting scalar quad lowering. Allow only
their audited integer/control-flow closure and exact normalize return
layout. Keep the opt-in off for other instances, the rest of compiler-builtins,
and every unproven layout. The .03 add body has 129 relocations, including
`R_X86_64_32S` references to local caller-location data; verify their object
provenance as well as call edges. Do not treat a symbol-name match or a
successful link as proof.

Required negative controls:

1. Wrong source ABI or representation (vector, non-scalar aggregate, or
   `u128` substituted for quad under register pressure) must not qualify.
2. A numeric cast, out-of-closure call or unresolved data relocation must
   refuse without publishing an artifact.
3. Removing the audited provider must leave an unresolved root and fail the
   closed link.
4. An alternate/competing provider (including the pinned LLVM quad object)
   or recursive path must fail provenance checking even if the link succeeds.

Only then run the pinned raw-pair oracle with link provenance proving the
Forge-emitted wrapper and body were selected. Keep archive promotion and
other quad helpers out of this gate.

#### Keep Rust instance identity separate from reference CGU ownership

A diagnostic replay of the exact captured rustc invocation printed eight
selected mono identities and aborted without writing a link artifact.
In this replay, the C wrapper body and Rust `add::<f128>` instance were in
CGU .03, the weak export wrapper in .09, and the three concrete
`<f128 as Float>` methods and two primitive bit methods in .00. In the pinned
LLVM reference archive, the corresponding owners are .03, .11, .04 and
.15. Its complete one-root closure spans six members:
**.00, .03, .04, .11, .12 and .15**. The independent inventory found 30
functions, 134 instruction-section relocation sites and 33 local data
sections. These are observations about different inputs, not a numerical
CGU mapping or a production allowlist.

A read-only comparison of those observations refused a changed type
substitution, an added native call, a changed data owner, modified source
or captured configuration, and an adjacent `Float::to_bits_signed` entry.
These mutations qualify the inventory comparator only. A subsequent exact
Nov 9 compiler-side diagnostic reached `FnAbi` and aborted before lowering
without writing a target artifact. It confirmed direct `f128` arguments
and return for the weak C export and Rust `add::<f128>`, direct
`f128`/`u128` payloads in opposite directions for the primitive bit
methods, and an indirect `(i32, u128)` return for `normalize`. The
resolved Rust add-to-normalize edge matched the native reference.
Comparing by native spelling joined only 27/30 functions; 12/35 resolved
MIR edges did not match native reference relocations. These observations
do not admit any instance or prove a Forge-built provider.

The smallest next check belongs in the existing diagnostic route from
`ForgeCodegenBackend::codegen_crate`, before lowering any CGU. Start with
`collect_and_partition_mono_items` and the actual `Instance` values.
Check `fn_abi_of_instance`, inspect the monomorphized MIR call/tail-call
operands, and resolve each direct callee by `DefPathHash` plus normalized
substitutions. Query that resolved callee's `FnAbi` before comparing typed edges with the reference evidence. Explain inlined or
intrinsic-only edges explicitly rather than matching CGU suffixes. Retain
exact source/config and relocation ownership checks, refuse unknown or
indirect edges, and abort without installing the CGUs or emitting an object.
