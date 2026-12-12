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
`FORGE_EXPERIMENTAL_X86_NONE=1`, and the paired [Asterinas PVH witness](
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

### Freestanding x86 archive selection regression

A linker KEEP rule protects an already selected input section; it does
not extract a separate archive member containing only the Xen note.
The review fix keeps ordinary x86-64 freestanding assembly with its
selectable Rust CGU. It leaves the pinned builtins scratch probe and
hosted target behavior separate.

Pinned November 9 musl regression `scripts/ci/forge-pvh-note-archive.sh`
passed all four cases: LLVM and patched Forge, each with mixed Rust plus
assembly and with an assembly-only selected symbol. Each produced one
selected note and function and left unreferenced archive members lazy.
The tested plugin SHA-256 was
`91984580ea0cc4c0bc42e54903996960a0b8697067db41bca99b1bbb9cd2cae1`.
This is a focused link qualification, not a full kernel boot with this
branch. The [separately verified Asterinas TCG boot](https://github.com/laputa-systems/asterinas/blob/e190e571f4779ca584531fe5e21ae49c7aac87c5/docs/forge-pvh-boot-witness.md#verified-forge-pid-1-boot-with-the-prebuilt-sysroot)
used Asterinas's source-level note co-location and Forge's freestanding
CPUID fix instead. No default, release, or Firecracker/KVM change.
