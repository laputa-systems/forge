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

## Division: independent reference and typed no-emission inventory

The immediate follow-up to Add/Sub is `__divtf3` from the exact Nov 9
`compiler-builtins/src/float/div.rs` (source SHA-256
`86fbee644525dfcd7ea9d1afad378fe97b55e49b33866eeecbd905fc0a0ced2e`).
It is not subtraction-sized: the native reference uses reciprocal
iterations, integer `u128`/software `u256` widening, iterator machinery,
Normalize, and cold control-flow code.

```sh
python3 div-vectors.py /absolute/new-vectors.bin
ARCHIVE=/absolute/pinned-llvm.rlib RUST_LLD=/absolute/pinned/rust-lld \
    sh run-div-reference.sh /absolute/new-vectors.bin
```

The integer oracle divides exact significands and rounds the quotient
directly, including subnormal ties and signed/nonfinite cases; it does
not emulate the reciprocal algorithm in the pinned reference. The
separate LLVM executable matched 84,716 raw cases and the absent-provider
negative failed closed. Exact vector SHA-256:
`80e8698a616a8e2de59382ee3cf004a672ff3bf13a49766bb6d22ee7067d1a18`.
The static reference executable SHA-256:
`b893c11ba383a2eeff60533de39070f4f959e3ad9e5abc659beb2de34cbd8f53`.

An auxiliary link with the same ordered inputs and `--emit-relocs`
also passed the corpus. Starting at the actual `__divtf3` in the link
trace, the independent linked-code scan found 74 functions, 168 direct
transfers and 162 local branches. Within those reachable function
address ranges, retained executable relocations confirmed 168 code
targets and 62 read-only data references. The latter resolve to 58
distinct input sections in the linker map, owned by CGUs .00 (52),
.06 (4), .02 (1) and .15 (1). These are reference observations, not
permissions for a candidate: do not copy the Add-only path/location
allowlist or treat a numeric immediate as a proven data pointer.

In the same captured Alpine paths, use `emit-quad-add.sh CAPTURE NEW_OUT
BACKEND div-inventory` for the exact pre-emission typed inventory. It
uses the existing instance and ABI visitor and cannot select an object
output or run with another wire mode. Do not change flags to obtain a
smaller reference, import the LLVM provider into a candidate, or claim
that the Forge archive/guest passes this division lane.

The exact typed inventory completed with 104 instances, 221 local direct
edges, two resolved intrinsics, and 14 upstream-locality boundary rows
(`X`). Row SHA-256:
`4c767eb9e53d3a14cd6e194e19c88b0a61d542095775a08d45961c6743eea6aa`.
The locality predicate is rustc's compiler-builtins
`is_call_from_compiler_builtins_to_upstream_monomorphization`, also used
by Forge's direct-call lowering before its trap path. The boundary rows
carry the exact resolved callee identity, owner, block, and FnAbi and do
not descend into unavailable upstream MIR. They are not evidence that
the Forge candidate actually emitted the expected traps. The conflicting
wire-mode negative recorded only logs and no artifact.

The immediate native gate is a genuine pinned `u256` ABI witness rather
than a new generic quad mapping. The exact Rust widening helpers take
two direct `u128` values and return a 32-byte, 16-aligned `u256` indirectly.
The `u256` shift takes that type as a Rust ABI Pair and returns it
indirectly as well. Qualify both real call edges, with independently
checked limb order, before authorizing the Div closure. Then record its
candidate-only data graph, the resolved cold traps, and run the full raw
corpus without an LLVM input. This checkpoint emits no Div object.

### Real pinned `u256` shift wire witness

The Div reference's linked `next_guess::<u128>` calls the real .02
`<u256 as Shr<u32>>::shr` with 127 in R9D. Its input comes from the
genuine widening multiply's indirect output. The shift receives an
aligned result pointer in RDI, the high `u128` low/high words in RSI/RDX,
the low `u128` low/high words in RCX/R8, and the count in R9D. It returns
that pointer in RAX and writes high `u128` at offsets 0/8 and low
`u128` at 16/24.

`ARCHIVE=/absolute/pinned-llvm.rlib RUST_LLD=/absolute/pinned/rust-lld sh run-wide-shift-reference.sh`
calls the actual archive symbol and proves its selected member in every
link. It checks 48 independent inputs at **every** count 0–255 (12,288
cases), with distinct four-word sentinels, exact integer expected values,
result pointer identity and redzones. The swapped Pair input exits 1.
The invalid count 256 triggers SIGILL in the exact pinned callee; linked
disassembly contains its `ud2`, and there is no undefined panic symbol.
Removing the provider fails closed. The existing Div reference replay
also rechecks the actual caller's count setup and direct call before all
84,716 arithmetic cases.

This is the real LLVM-side contract for one concrete rustc layout.
It is not permission to enable generic aggregate or vector transport, and
it does not prove that Forge emits the same ABI or cold trap.

### Forge-only isolated wide shift

On the captured Alpine paths, select `wide-shift` as the fourth replay
argument. The scratch emitter locks the real .02 implementation by
DefPathHash, exact pinned source contents, pure integer Pair/indirect
FnAbi, and the five-instance typed closure including the one upstream
panic boundary. Quad transport remains off. Its explicit data gate
accepts only the exact immutable overflow message, two source paths
and seven owned location pointers: six at the `impl_common!(u256)`
expansion and one from `fmt::Arguments::from_str`. The initial
overly narrow message-only gate returned a diagnostic and no object.

```sh
bash emit-quad-add.sh /absolute/capture /absolute/new-out /absolute/backend.so wide-shift
ARCHIVE=/absolute/pinned-llvm.rlib RUST_LLD=/absolute/pinned/rust-lld \
    sh run-wide-shift-reference.sh /absolute/new-out/forge-wide-shift-probe.o
```

The reference archive in candidate mode only supplies the rejected
competition control, never a candidate link input. The native object
retained two local call edges, one code-to-message reference, and the
seven pinned read-only location pointers. It had no undefined symbols,
SIMD or dynamic dependence. All 12,288 exact results matched the LLVM
reference and integer oracle; the Pair swap exited 1, out-of-range 256
trapped with SIGILL, and no-provider and conflicting-mode controls
refused. The Forge candidate object SHA-256 is
`6d8f7ffad34a207ed1f7680bd8de742af9947be6b169b970b51466a02b9c9cbd`.

A second, supplemental outgoing-call witness uses the checked-in
`wide-caller.rs` with the same Forge backend (target
`x86_64-unknown-none`, edition 2024, library object, static relocations,
no red zone, panic abort, no LLVM fallback and no quad transport):
the optional second argument to the harness is that object. The
Forge-emitted caller reached the real Forge-emitted pinned shift and
passed the same 12,288 cases. It is an ABI-only caller, not a claim that
Forge has emitted Div's real `next_guess`. The validated Add output
stayed byte-identical and the Div diagnostic receipt did not change.
This mode publishes no archive or guest artifact.

### Forge-only isolated division

The fourth replay argument `div` emits only the source-locked actual
`__divtf3` closure. It checks the captured 341-row typed manifest,
including its exact previously verified wide-shift identity, and
uses the backend's normal compiler-builtins cold-boundary trap rule.
The first data-gated replay refused with no object. Review then
reconstructed all 117 hashed declarations against their independently
decoded contents: 103 source locations with exact zero-addend pointers,
eight source paths and six static panic/precondition strings. This
authorization is not allocation-ID based, and does not admit unrelated
data, imports, assembly, aliases, mutable data or dynamic linkage.

```sh
bash emit-quad-add.sh /absolute/capture /absolute/new-out /absolute/backend.so div
ARCHIVE=/absolute/pinned-llvm.rlib RUST_LLD=/absolute/pinned/rust-lld \
    sh run-div-reference.sh /absolute/div-vectors.bin /absolute/new-out/forge-quad-div-probe.o
```

The LLVM archive supplies the explicit rejected-competition control,
not an input to the candidate link. The candidate object SHA-256 is
`2b8cf8f707c851ef1ecb905354938127a69e26e1519f109d770333f505741a7e`.
The exact candidate-only ELF
`b0a21f42de93349de941230c32e47edd63a893556fdf7bb9b9d95dd5f26cdaa7`
and a relocation-preserving audit link both matched all 84,716 raw
integer-oracle divisions; the separately linked LLVM reference also
passed. The independent linked scanner traversed 74 functions, 158 local
direct transfers, 180 local branches and 60 RIP-relative read-only data
references, with no unresolved symbol or SIMD. The readback proved the
actual private division chain reaches the qualified wide shift and its
two retained Normalize call sites. Missing, competing and conflicting
mode controls refuse.

The emitted object contains 103 data-to-path relocations. Its 218 code
relocations are 158 local code calls and 60 reads of immutable local
data; the linked input map matches 54 source locations and all six
message starts exactly, with no address-like immediates counted as
proof. The literal origins in candidate machine-code offsets are:

| Literal owner | Body offset | Bytes |
| --- | --- | --- |
| `reciprocal_precision::<f128>`, full iteration | `0x0f` | 37 |
| `reciprocal_precision::<f128>`, invalid iterations | `0x98` | 28 |
| `<u256 as Shr<u32>>::shr`, overflow | `0x2b` | 36 |
| `u128::unchecked_shr` precondition | `0x0d` | 185 |
| `u128::unchecked_shl` precondition | `0x0d` | 185 |
| `usize::unchecked_add` precondition | `0x15` | 186 |

These are exact scratch receipts, not generic promotion or valid
execution of cold trap paths. The reviewed placement and contents are
version-bound. They neither stage the complete compiler-builtins archive
nor change the guest or its default codegen.

On the final backend the previous Add, Sub and standalone wide-shift
objects were byte-identical and passed their full native replays. The
read-only diagnostic remained byte-identical at stable typed-row scope.

## Independent emitted-object gate

The scratch-only `audit.py` admits a list of **native x86-64 relocatable
objects**, not an archive, and inventories their exact bytes, allocated
sections, definitions, undefined symbols (including weak externals), and every
allocated-section relocation. Relocation rows record source section and
offset, type, signed addend, destination symbol metadata, and destination
section index/name or undefined status. Section indexes preserve ownership
when the relocation targets an unnamed local section symbol. The inventory
also captures the allocated data bytes by digest.

After the candidate Forge emission exists, capture an inventory and review it
independently against the pinned compiler/source/options, typed MIR/FnAbi
identities, raw disassembly, and reference oracle. **Do not auto-approve a
candidate by generating and accepting its own manifest in a single run.**
A digest identifies the bytes, not which compiler created them.

```sh
python3 audit.py --provider quad-root.o start.o vdata.o driver.o quad-root.o quad-body.o > observed.json
# After independent review, use the exact reviewed inventory:
python3 audit.py --provider quad-root.o --expected reviewed.json \
    --rust-lld /absolute/pinned/rust-lld --output forge-quad.elf \
    start.o vdata.o driver.o quad-root.o quad-body.o > verified.json
timeout 12s ./forge-quad.elf
```

Both audits accept `--root __multf3` (or another listed scalar helper)
when replaying a different provider. Review that root's exact object inventory
and linked control flow separately; do not reuse the Add manifest.

The examples assume that the two candidate objects cover the actual complete
closure; pass additional separately audited object files if needed. Compile
the reference fixture's `start.S`, `vdata.S` and uninstrumented driver exactly
as in `run.sh`, with the pin-checked vector corpus. The proof link snapshots
the reviewed object bytes, explicitly uses only those objects with the Nov 9
musl rust-lld by digest, checks the selected root in the linker trace, and
refuses an executable with dynamic segments or unresolved symbols. It
publishes the test ELF without clobbering an existing path and records the
image digest. Supply `--musl-loader /absolute/loader /absolute/libdir` only
when running the pinned linker on a test host without the native interpreter
installed. This is a scratch proof, not a change to the guest link or archive
writer.

A competing public provider is rejected even if it is weak or hidden in an
archive that the linker would not extract. Unresolved external symbols,
relocation-recognized code cycles, and changes to recorded code or data
ownership also fail closed. The verifier does not recover indirect control
flow or intra-section branches without relocations; disassembly and typed-IR
review still have to establish the complete call and data closure. It does not
admit unreviewed candidate archives. An archive/final-guest test must audit the
actual inputs and link map separately.

`RUST_LLD=/absolute/pinned/rust-lld sh audit-test.sh` runs a synthetic native
positive and missing-provider, unresolved-helper, competing weak object,
discarded weak archive, cyclic call, altered data, and no-clobber controls.
Optional `LLVM_ARCHIVE` runs the competing-provider negative using the exact
pinned LLVM .11 member; optional `MUSL_LOADER` and `MUSL_LIBDIR` run the pinned
linker via an explicit loader. Neither the synthetic fixture nor the LLVM
oracle is a Forge-emitted quad-add qualification.

### Post-link direct-control-flow discriminator

After the input gate, use `audit-linked.py` to follow direct calls and tail
jumps starting at `__addtf3` in the **unwrapped** static ELF. It prints the
reached named bodies and their hashes, transfer offsets, local branch
targets, and observed RIP-relative data owners. Intra-function control
transfers must land on decoded instruction boundaries; recursion, indirect
transfers, unknown executable targets, and ambiguous function addresses are
rejected. This pass checks actual linked instructions even when the assembler
resolved calls within one section without leaving a relocation.

Inspect its report independently and use `--expected reviewed-linked.json`
to compare a replay. Pin the precise required unwrapped edge with
`--require-edge CALLER_SYMBOL NORMALIZE_SYMBOL COUNT` (arguments are the
caller symbol, destination symbol, and positive static edge count). Do not
assume a Forge build must match LLVM code addresses or retain the same
number of instructions. Use the pinned LLVM path for comparison, not as a
substitutable provider. `run.sh` checks the LLVM reference's known direct
chain and rejects the separately instrumented link as an unwrapped witness,
even though both binaries pass the arithmetic corpus.

The linked inventory distinguishes data-looking immediates from proven
references: x86-64 immediates can be integers coincidentally in a mapped
range. Use the exact pre-link object/data relocation audit for their actual
ownership, and use the explicit linker trace/input record to disprove a
competing provider. A final ELF alone cannot show which archives the linker
ignored. This is a narrow Freestanding x86-64 check using GNU `objdump`, not
a general disassembler, indirect-call proof or guest qualification. A
reviewer can pass `--inline-data FUNCTION OFFSET HEX` only for exact fixed
literal bytes at the end of a named executable function; an unused policy,
byte change, or branch into the declared literal fails closed. This names
literal storage, not a proof of indexed loads or arbitrary executable data.
The `audit-linked-test.sh` controls include a same-section Normalize call with
no ELF relocation, a successful-but-bypassed Normalize, recursion, indirect
calls, and a RIP-relative reference outside data.

### Integer exponent: pinned LLVM baseline

Use `ARCHIVE`, `RUST_LLD` and optionally `MUSL_LOADER`/`MUSL_LIBDIR`
as for division, then run `./run-powi.sh`. The reference links the pinned
archive exclusively. Its public `__powitf2` is from CGU .13 and the private
wrapper from .14. The actual generic Rust power body invokes
`MulAssign<f128>` twice and `Div<f128>` once; following those trait
implementations reaches `__multf3` .01 and `__divtf3` .06. The
signed exponent travels in EDX after the two integer-carried quad limbs.

The independent oracle uses staged integer binary128 rounding (not one
correctly rounded mathematical power): product and square are rounded
before the next step, and negative exponents reciprocate the computed
power. The 44,560 cases include both signs of zero, subnormal/normal
boundaries, signaling NaN payloads, infinities, zero exponent, and signed
exponents at and around every power of two through INT_MIN/INT_MAX.
There is no Forge proof implied by a successful LLVM replay.

For the opt-in native proof, run `emit-quad-add.sh CAPTURE OUT FORGE powi`
inside the exact pinned Alpine receipt environment. Its typed manifest
contains eight concrete bodies, nine direct edges, and exactly two
primitive operation sites (one Mul and one Div), with no skipped upstream
boundary. The actual helper source ABIs are checked independently as
non-unwinding direct C two-quad inputs and a quad output. The only admitted
source-level read-only data are the NUL-terminated `pow.rs` path and three
immutable location records: 11:13 and 17:9 for `MulAssign`, and 13:9 for
the fixed single-bit shift assertion. The latter is included in the
compiler data inventory even if not referenced by retained machine code.

Use `./run-powi.sh POWI_OBJECT NATIVE_MUL_OBJECT NATIVE_DIV_OBJECT` to
link only the three exact Forge providers (no LLVM input). Checks cover
missing PowI/Mul/Div and competing real LLVM weak providers. Set
`KEEP_PROOF` to an absolute nonexistent directory to preserve the
static candidate image and linker map. This is not a builtins archive or
full guest build.
