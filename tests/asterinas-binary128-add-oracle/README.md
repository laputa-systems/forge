# Nov 9 binary128 add reference

This source-only replay is an LLVM-oracle fixture, not a Forge archive or a fallback.
Copy the fixture to a fresh scratch directory. Generate vectors there with
`python3 generate.py`; this independent oracle generator is not a build or
runtime dependency. In the same directory on the pinned Alpine/musl host,
provide absolute paths to the captured compiler-builtins archive, rustc,
and rust-lld:

    ARCHIVE=/absolute/compiler-builtins.rlib RUSTC=/absolute/rustc RUST_LLD=/absolute/rust-lld sh run.sh

Both pin checks are mandatory. Run without replacing the archive or adding another
provider. No archive, generated vectors, object or executable is included here.

The integer model decodes each finite operand as an exact signed multiple of 2^-16494
and rounds once when packing binary128. It tests 108,143 pairs, including every finite
exponent for cancellation, both parities at ties across eligible exponents, signed
zero, subnormals, finite/overflow boundaries, infinities, and NaN payload/sign. It is
not exhaustive over all binary128 pairs, rounding modes or FP status flags.

The primary executable calls the actual C __addtf3 symbol through the verified
four-GPR two-limb argument layout and RAX/RDX return layout. Exact link trace/map and
linked machine code assert .11 public C wrapper → .03 mangled C wrapper → .03 private
Rust add::<f128> → .04 Rust Float::normalize call sites. Link without the provider
must report undefined __addtf3 and produce no ELF.

The separate wrapped binary inserts only a counter before tail-jumping to the
original .04 normalize, with no argument or result mutation. It verifies two hits
for minsub + 2*minsub then repeats the corpus. The primary arithmetic result is
always uninstrumented. It does not qualify any future Forge provider, ABI or archive.

## Primitive integer lowering, without a quad provider

With the same pinned rustc and rust-lld, run
`RUSTC=/absolute/rustc RUST_LLD=/absolute/rust-lld sh integer-leaves.sh /absolute/forge-plugin.so`.
This is a separate fixture: it generates and links only its seven Forge
integer leaves, an independent limb-based C oracle and the minimal entry point.
It checks i32/u32/u128 wrapping subtraction, u128 leading zeros and unsigned
u128 less-than, greater-than and greater-or-equal. Each optimization level
(O0 and O2) exercises 75,664 combinations covering equal inputs, signed
boundaries, cross-limb borrow and ordering, every one-hot CLZ position,
all-zero CLZ and fixed-seed random vectors. The no-fallback Forge leaf objects
have no calls, text relocations or undefined symbols. The static replay links
without libc, Rust core or a compiler-builtins archive. A separate negative
object deliberately calls another function in the same object; it is refused
even though its undefined-symbol list is empty.

The leaf operations match the primitive kinds of the nine unmatched typed MIR
edges in the add inventory. The fixture does not compile those actual Rust
instances or admit any closure edge: their instantiation, localized lowering
and final call/data relocation coverage must still be proved. In particular,
comparing the reference wrapper types rather than the integer values can
introduce O0 local calls, despite returning the same values and having no
undefined symbols.

## Exact pinned Normalize instance (isolated object)

With the patched Forge plugin built for the Nov 9 musl rustc, run the
following on the host with the exact captured OSDK inputs mounted at their
original paths. These commands emit and test an experimental side object,
not an rlib, guest provider, or replacement sysroot:

```sh
bash emit-normalize.sh /work/builtins-osdk-trace.L2cwgi/captured \
  /absolute/fresh-output-dir /absolute/new-forge-backend.so
ARCHIVE=/absolute/reference-builtins.rlib RUST_LLD=/absolute/rust-lld \
  sh normalize-probe.sh /absolute/fresh-output-dir/forge-quad-normalize-probe.o
```

The opt-in probe keys the selected real MonoItem and its three resolved integer
callees by the pinned DefPathHash and ordinary, empty instance substitutions.
It checks each concrete FnAbi, including the hidden 16-byte-aligned return
pointer for the Rust `(i32, u128)` tuple. The scratch driver compiles only these
four instances. Their primitive operations inline; the sole global definition
is the exact hidden Normalize symbol already referenced by the pinned add
body. No function import, assembly, data dependency or code relocation is
needed. Debug and EH metadata can still relocate to the sole function.
The original source still checks overflow. Forge already turns an upstream
panic into a trap in compiler-builtins; this probe applies the same verified
predicate before allocating a caller location the trap cannot consume.

The only target output is the named scratch object (created without clobber;
the compiler invocation deliberately aborts before any normal link or archive).
The two test links each use exactly one definition: the new Forge object
or the pinned original .04 LLVM member. Both pass 65,648 nonzero subnormal
inputs checked by an independent integer limb oracle, and trap on the
intentional out-of-domain shift-overflow case. Without either definition
the link refuses to construct an ELF. The actual `__addtf3` path and other
helper bodies, data references, archive admission and whole guest are not
qualified by this normalize-only object.

## Real pinned `__addtf3` (isolated Forge candidate)

Build the plugin from this source with the pinned Nov 9 compiler. Replay the
original captured OSDK invocation in its Alpine paths using a fresh scratch
output directory:

```sh
bash emit-quad-add.sh /work/builtins-osdk-trace.L2cwgi/captured \
  /absolute/fresh-output-dir /absolute/new-forge-backend.so
RUST_LLD=/absolute/pinned/rust-lld sh run-forge-candidate.sh \
  /absolute/fresh-output-dir/forge-quad-add-probe.o /absolute/vectors.bin
```

Run `generate.py` separately to make the pinned integer-model vectors.
The launcher's only target file is a new ET_REL; the compiler aborts before
ordinary rustc publication. The default backend, compiler-builtins archive,
and OSDK guest do not load this object. This scratch mode is not enabled by
the earlier scalar transport experiment alone.

The exact local C root is walked through its fully resolved mono instances.
The reviewed receipt freezes 37 ordinary typed nodes, 115 direct call
sites, and one intrinsic (`ctlz::<u128>`), including concrete FnAbis and
the Rust hidden Normalize return. The graph is acyclic. Twenty-seven
of the 30 native LLVM reference functions have exactly the same object
spelling; the three different spellings are the known identity-checked
inner C wrapper and two Float wrappers. Seven additional core integer
methods inline locally. No padding guessed from a mangled name authorizes
either a function or a relocation.

The IR gate permits only the actual 32 pinned LLVM line/column tuples,
with exact 24-byte align-8 layout and one offset-zero, addend-zero local
pointer each, and the shared align-1 92-byte path slice ending before the
stored NUL. Zero imports or assembly are allowed. The Forge candidate
emits 30 native functions and the 33 read-only data objects, with one
externally linkable hidden `__addtf3`. The 96 direct text calls account to
29 reviewed typed caller/callee pairs. All 32 text-to-data relocations
and 32 data-to-path pointers stayed local; no undefined symbols remained.

Clean replay reproduced the Forge object SHA-256
`8186f7c7dea2a3834ff3bd8035b6d24d6e9af3e98c20b3cd17a3b7a2c443ef0e`.
The Forge-only static replay passed all 108,143 independent vectors,
including the subnormal, cancellation, overflow, signed-zero, infinity,
and NaN cases. The no-provider link fails at exactly `__addtf3`.
The original Normalize launcher reproduces its separate object bytes.
This does not qualify other quad routines, a replacement archive, an OSDK
guest link, or a production Forge backend.

## Whole-crate staging preflight (refusal only)

The Add scratch provider is not evidence for a Forge-built compiler-builtins
archive. `FORGE_TRY_PINNED_QUAD_ADD_BUILTINS=1` attempts to admit its wire
contract through the actual trusted checker/source/output staging front
door. It verifies the same exact Add manifest, then checks typed concrete
argument/return layouts and MIR locals of other instances across all CGUs
before constructing any Forge representation. It deliberately emits no
CGU or archive; even a zero-count result is not a whole-crate admission.
Do not combine it with the isolated provider or inventory switches.

Build the pinned Forge backend with
`FORGE_TRUSTED_BUILTINS_CHECKER_BLAKE3` set to the trusted native checker
digest, as for the existing staging flow. Check refusals in the private
scratch root (each test creates a fresh child):

```sh
bash check-builtins-quad-preflight.sh /work/builtins-osdk-trace.L2cwgi/captured \
  /absolute/private-root /absolute/private-root/trusted-checker \
  /absolute/private-root/wrong-checker /absolute/new-forge-backend.so
```

The exact replay found all 37 Add instances in the whole CGU inventory,
but recorded 223 other functions with concrete f128 ABI or storage, including
16 indirect returns. This is not a count of raw v128 IR values or an ordered
list of later native codegen failures. Unadmitted roots include scalar
conversion and arithmetic helpers, plus Complex f128 returns; private
state/status paths include FpResult f128 returns. An intentionally wrong
checker, a preflight without staging and incompatible stage/isolated switches
also refuse before emitting files.

`__subtf3` is the narrowest next source candidate: the pinned wrapper
flips the second f128 sign bit via integer bit transport and calls Add.
Prove both actual roots and the native edge together before extending
exact admission; `__multf3`, `__divtf3`, and the aggregate returns need
separate closure and ABI proofs. No mixed LLVM archive is admitted.
