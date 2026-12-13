# Pinned binary128 comparison cohort

The pinned November 9 x86-64 freestanding compiler exports seven comparison
roots: `__eqtf2`, `__getf2`, `__gttf2`, `__letf2`, `__lttf2`, `__netf2`,
and `__unordtf2`. Each accepts two direct f128 values in the established
two-limb wire and returns one direct signed 64-bit word. The `ge`/`gt`
roots return -1 on unordered, the `eq`/`ne`/`le`/`lt` roots return +1 on
unordered, and `unord` returns a Boolean integer.

The independent C oracle compares split unsigned IEEE magnitudes and
handles signs, signed zero and NaN explicitly. It checks every root on
460,304 operand pairs (3,222,128 results): both signs for edge and
all normal exponent boundaries; ±0 equality, subnormals, normal and finite
limits, infinities; every one-hot NaN payload of either sign and operand
position; and fixed-seed random values in both orders. No host f128,
libc, LLVM fallback, or provider is used by the oracle itself. This is not
a claim about floating-point exception flags or an exhaustive proof.

Run the checksum-pinned LLVM reference in its own static link:

```sh
RUST_LLD=/absolute/pinned/rust-lld sh /source/run.sh reference \
  /absolute/pinned-reference-builtins.rlib /absolute/new-llvm-output
```

All seven providers were traced to the exact LLVM archive and passed.
The no-provider control fails with all seven unresolved and leaves no ELF.
The linked LLVM closure contains 28 functions and two caller-location records
at `cmp.rs:76:20` and `cmp.rs:125:20`, each a read-only, aligned, 24-byte
record referencing the same 92-byte source slice. These restrictions
are independently checked against the Forge input. No archive, generated
binary, or vectors are included in this fixture.

## Isolated Forge replay

Build Forge for the pinned Nov 9 musl rustc. In the exact captured OSDK
scratch paths, emit and run the audited comparison cohort:

```sh
bash /source/emit-cmp.sh /work/builtins-osdk-trace.L2cwgi/captured \
  /absolute/new-object-output /absolute/new-forge-backend.so
RUST_LLD=/absolute/pinned/rust-lld sh /source/run.sh candidate \
  /absolute/new-object-output/forge-quad-cmp-probe.o /absolute/new-forge-output
```

This dedicated opt-in checks the whole acyclic 79-row typed manifest:
32 concrete functions and 47 direct call sites, with no intrinsics.
The reference's 28 native functions reconcile with 20 exact spellings
and eight identity-checked private wrappers. Four additional core
comparison methods inline locally. All seven public C roots are tested
against their actual signed word-sized return ABI.

The Forge object has 28 native function definitions (seven hidden global
roots, 21 local helpers), with 40 native direct calls attributable to
34 reviewed typed edges and two local code-to-location references.
Both location data objects point to the single exact source path.
The output has no unresolved symbols or unrelated global providers.
The independently linked LLVM and Forge executables both pass the same
3,222,128 integer-oracle results without co-linking providers. Clean replay
reproduces the Forge object SHA-256
`8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5`.
The previously verified Add and Mul probe object bytes do not change.

This does not qualify a full compiler-builtins archive, a guest link,
other architectures, or the default Forge backend.

### No-output original-CGU preflight

On pinned Nov 9 Alpine, run `./collect-stage.sh CAPTURE NEW_OUT BACKEND`
with the 71a4c151-code diagnostic backend (built with a docs-only
checkpoint); it verifies the exact source and captured argv/env digests
and the observed backend SHA. The captured environment is hashed, not
inherited. The existing no-output compare inventory is combined with
rustc's original mono-item ownership readout. No archive admission,
compiler rewrite, object, or guest link occurs. On the host use
`python3 verify-stage.py NEW_OUT --test-negatives`.

The replay reproduces the existing exact typed closure SHA
`8afcd2e625c6a25931fe600a5cd9777866b8e1db7f7c58f98d21ec6029ea13ee`
(32 nodes, 47 edges) and adds 16 original owner records, including both
internal .13 workers. Six .13 source wrapper bodies call the enum
worker. The separate unord wrapper calls the bool/Zext worker. Their
seven weak entrypoints belong to five other original Forge CGUs; the
stock LLVM object's internal comparator is in .05, not .13. The
canonical negative-tested JSON SHA is
`b103fc231666fa69cfb111daf04163787474442ab96feecb535a3a791f5c8c21`.

The validator mutates copies of the captured receipt: same-size unsigned
integer and vector arguments, an incorrectly widened result, a missing
owner, duplicate owner and stock LLVM owner substituted for the Forge
one all fail. These are receipt-contract tests, not yet native ABI
differentials. The standalone candidate SHA above remains valid evidence
for that separate object only; it keeps its workers local and does not
replace the source-owner routing proof for a staged candidate.

### Direct native Rust result ABI, separate from CGU admission

Run `run-workers.sh reference <pinned LLVM archive> <fresh out>` and
`run-workers.sh candidate <pinned standalone Forge object> <fresh out>`
with the pinned `RUST_LLD`. Neither invocation builds or admits any compiler
code. This supplements the stage inventory: the two real local f128 workers
are called with their four GPR words, and their byte results are
read as Rust enum discriminants 0/1/2/3 and Rust bool 0/1, not C `isize`.
With two arguments and no preceding parameters the experiment cannot distinguish
the semantic f128 GPR split rule from raw two-word integer arguments under
register pressure; the exact typed receipt is still mandatory.

A symbol-binding-only test copy exposes those two workers. The before/after
section byte dumps and named relocations (including addends) must agree. Exact
LLVM support members can resolve only in the reference link. The candidate uses
only the Forge object, with no stock archive or loader. Both independently pass
460,304 bit pairs (920,608 checks per provider) against the limb oracle.
Unmodified LOCAL linkage fails to link the test; reversed limbs and a wrong
C-style enum contract must both fail at runtime. Verified Alpine images:
Forge `82f8f4324caea33e94d666aaea3452492639fb0cc347e6dda716de67ad0f0be6`
and LLVM `ef28d0fded9c728b9651ee4b189208c2eb6adbd1912bea18f9daf0ed39e74766`.

The LLVM archive has one WEAK definition per C root. The standalone Forge
object has one GLOBAL HIDDEN definition per C root and consolidates all callers
and local workers. It therefore **does not qualify** for staged weak export
ownership; test-only worker exposure must never supply a stage input. The next
native stage gate must preserve local cmp/unord and original external Rust
wrappers in `.13`, with the actual seven weak C root owners from `verify-stage.py`
(in `.04/.07/.08/.12/.15`). Require original wrapper-to-worker edges and the
actual original cross-CGU imports plus unique weak linked providers; refuse a
strong promotion, local export, owner drift, or duplicate provider. The
unchanged wide-vector refusal remains in effect without such an owned route.
