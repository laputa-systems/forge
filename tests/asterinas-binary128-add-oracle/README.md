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
