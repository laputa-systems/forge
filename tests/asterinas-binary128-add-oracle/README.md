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

## Isolated quad subtraction extension

The source-locked `__subtf3` is not a synthesized function. The pinned
source calls primitive `to_bits`, XORs only the binary128 sign bit, calls
`from_bits` and enters the actual C add implementation. The two-root
scratch mode starts from both public roots and compares all resolved
typed instances, ABI slots, and direct edges against the Add manifest
plus the independently inspected Sub delta. The Add caller-location
data gate remains unchanged. Nothing enables whole-crate quad transport.

In the captured Alpine scratch paths, run the existing replay driver
with fourth argument `sub-inventory` (no emission) or `sub` (fresh
scratch object only). `sub-refused` adds the conflicting Add mode and
must produce no object. This shares the exact rustc/source/OSDK invocation
pins; the compiler also hashes both pinned arithmetic source files.

Generate the original addition corpus with `python3 generate.py`, then
derive the subtraction corpus with
`python3 sub-vectors.py vectors.bin sub-vectors.bin`. This changes only
the second operand's sign in each fixed input record, retaining the
integer oracle's result and edge coverage without using either compiler
provider to calculate expectations. The two sign-zero selections, NaN
payload/quieting, cancellation, ties, boundaries and overflows remain in
the 108,143 cases. Run:

```sh
ARCHIVE=/absolute/pinned-llvm.rlib RUST_LLD=/absolute/pinned/rust-lld \
    sh run-sub.sh /absolute/forge-quad-sub-probe.o /absolute/sub-vectors.bin
```

The Forge ELF's only non-fixture input is the reviewed two-root Forge
object. The LLVM reference is linked and run separately. An absent provider
must leave an unresolved root; a second LLVM provider must be rejected
before the candidate link. An exact reusable implementation is still
a scratch experiment, not evidence that the complete Forge archive emits.

On the pinned shared capture, the reviewed delta was two concrete C
functions plus four call edges, with all 153 existing Add manifest rows
unchanged. The Forge-only object SHA-256 was
`23cd798387c30c1ad143a257b835b9e727e1c8c6e0b8bf4abdb98279f47ef6e4`.
The linked witness reaches private Sub, private Add, then generic Add,
without an LLVM input, and both isolated Forge and LLVM executables passed
the 108,143-case subtraction corpus independently. The no-provider,
competing-provider, conflicting-mode and missing-delta controls refused.
The unchanged original Add mode emitted byte-identical output and passed
its 108,143-case replay on the same backend.
