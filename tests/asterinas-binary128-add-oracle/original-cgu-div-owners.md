# Nov 9 original-CGU Div owner receipt

This is a diagnostic, not Div lowering or archive admission. It runs the
existing trusted scratch checks, inspects three local compiler items before
IR preparation, and terminates intentionally without producing an object or
archive. It does not validate the shared normalize, widen/shift, or data
dependencies needed by the eventual native body.

Pin: the same Nov 9 rustc and compiler-builtins invocation used by the
[original-CGU comparison replay](../asterinas-binary128-cmp-oracle/README.md).
With the private scratch root, trusted checker and musl backend built for
this source, invoke `audit-original-cgu-div.sh` with the capture,
scratch root, backend, checker, and one of the following modes:

- `div`: three owners and two resolved direct bb0 calls, then `QDI_END`.
- `div-wrong-cgu`: the same input with one codegen unit; refuse before
  owner proof or lowering.
- `div-naked`: request the diagnostic without scratch admission; refuse.
- `default`: omit all scratch flags and preserve recursive-lowering refusal.
- `staged`: omit the diagnostic; the staged integer ABI guard still fires
  and the diagnostic does not appear. The first failing item varies with
  codegen scheduling (quad Add and quad Pow in the observed controls).

The verified receipt was:

| Item | Original Forge CGU | Linkage / visibility | ABI |
| --- | --- | --- | --- |
| `__divtf3` | .06 | WeakAny / Default | C |
| `float::div::__divtf3` | .14 | External / Hidden | C |
| `float::div::div::<f128>` | .14 | Internal / Default | Rust |

Each boundary takes two direct 16-byte, 16-aligned scalar `f128` arguments
and returns direct scalar `f128`, without variadic or unwind support. The
resolved edges are public root → C wrapper → Rust worker. The pure LLVM
reference’s CGU placements must not substitute for these Forge owners.

Backend SHA-256:
`f6f1f556a326cfcd6a18dcd5a3ec080851033f6653d9e62501d3eb3cd23ad31f`.
Positive stderr SHA-256:
`ae7e218cbcf8ee6c1a633234880a49a0f7237ee71d561c4cbd7efcd143d34756`.

## Shared helper diagnostic

Use `audit-original-cgu-div-shared.sh` with the same four paths and one of
`div-shared`, `div-shared-wrong-cgu`, `div-shared-naked`, or `div`.
The extension resolves seven exact MIR calls and verifies each callee's ABI
against its pinned typed manifest row. It inventories, but never creates or
reassigns, original MonoItem owners. Each helper had exactly one owner:

| Helper | Original Forge CGU | Linkage / visibility |
| --- | --- | --- |
| f128's integer normalize helper | .00 | External / Default |
| u128 widen_mul | .00 | External / Default |
| Div next_guess::<u128> | .14 | Internal / Default |
| u256 shift | .00 | External / Default |

The two worker normalize calls, the worker and two next_guess widen calls,
the worker's next_guess call, and its u256 shift call match their existing
layouts, including the tuple and u256 aggregate return modes. This inventory
does not validate native relocations, lower Div, or qualify any provider.

Wrong CGU count and a naked shared selector were refused; the original
owner-only receipt was byte-identical when the shared selector was unset.
All four cases produced only stdout/stderr and no objects or archive.

Backend SHA-256:
`b4f289440d9f0d15356ee08dba009c53a9f0edbc038d3b72fc5c20ee2cc4f017`.
Shared positive stderr SHA-256:
`94cee27477520fe55985dc7e443dcad7993ec6fa90d415acdc922b1f754bcce4`.

## Original-owner Div IR replay

`audit-original-cgu-div-ir.sh` uses the same pinned capture and trusted
scratch entry. `div-bits` checks 13 exact bit-transfer sites, two
straight-line core transmutations, and four integer argument lanes plus
two integer return lanes for each selected function. `div-ir` checks
their lowered IR and all seven shared integer-helper edges without changing
those signatures. The .00 helpers remain imports; next_guess keeps its
local .14 owner. This lowers selected items, not entire CGUs.

The inbound census found two explicit MIR calls (root to wrapper and
wrapper to worker) and one primitive f128 division site, the monomorphic
`<f128 as Div>::div` at bb0 statement 0. Ordinary Forge lowering turns that
primitive into a V128 `__divtf3` call. The integer ABI must not enter a
provider archive before reconciling that caller, verifying the native
link and call edges, and passing the division oracle.

Wrong CGU count, naked selectors, unchanged default recursion refusal,
and the ordinary staged ABI refusal are negative controls. Both selected
diagnostics stop before emitting an object or archive.

Backend SHA-256:
`c213b4971edb854bcab2ab421cccd94c0748027cf1d64bbd1408ea8eec0113e2`.
Selected IR stderr SHA-256:
`44869d495df4b3fb7cc4b80a771ae85f227bf3258790bcd24382bfa9d3c02b0b`.

### Selected native object diagnostic

`div-native` runs the same selected IR through the real Forge compiler.
Two x86-64 ELF relocatables are created in memory and discarded. The .06
weak public root relocates to the .14 wrapper, the wrapper relocates to
the local worker, and all seven shared integer-helper relocations survive.
The partial .14 object deliberately has 54 unresolved symbols, including
the original .00 helper imports. This is not a closed linked provider or
a substitute for the numerical oracle. It does not install, link, or
publish any object.

Native diagnostic backend SHA-256:
`d1a0d037cc502a7f15ef2e6b4938fc79ad74042ff77f8cc5eae472165ac1b3ed`.
The script pins both object digests and checks the selected relocation
count, weak provider and unresolved-symbol count.

### Provider census and reverse ABI calls

`div-providers` resolves each undefined ELF symbol from the two selected
native fragments to the original 16-CGU MonoItem inventory. Every import
has exactly one eligible original owner: an internal definition must be
in the importing CGU; an external one can supply a cross-CGU call. Of the
54 imports from .14, 26 are in .14 itself; the other 28 are in .00 (5),
.01 (14), .03 (1), .08 (1), .09 (2) and .12 (5). The one .06 import is
the original .14 wrapper. Eight symbols have other internal copies;
those are not substitute providers. None of these counts proves
transitive closure or a successful link.

The switching point is the pinned core f128 `Div::div` primitive in .12.
It has five resolved direct MIR callers across four original bodies:
fmod (.05 bb16), complex division (.06 bb19 and bb25), rint_status
(.07 bb0) and Pow (.15 bb8). A change to the primitive's callable ABI must
account for all four, not Pow alone. Preserve the original failing archive
gate until exact link results, numeric oracles and caller ABI agree.

Provider-census diagnostic backend:
`2a39b6190ba3b85e80528a54910c74399012891d2552a91bf51ee0dfe099b66d`.
Both native object digests are unchanged. The script additionally checks
the complete sorted provider/primitive ledger and rejects naked scope.

### Closed original-owner numeric witness

`div-closure` follows actual ELF imports, admitting only original owners
with exact types and FnAbi rows in the pinned Div manifest. No symbol may
use a local copy from the wrong CGU. Six expansion rounds reach 102
selected items in 12 original CGUs, 70 named native definitions and 44
cross-CGU symbol imports, each with an eligible native definition.
Ordinary scratch and default behavior remain unchanged.

`div-objects` writes the final 12 objects only into a new private numeric
witness directory under the admitted scratch output. It does not build
an archive. Pass that directory and the pinned Div vector file to
`run-original-div-numeric.sh` with the same linker and LLVM reference
variables as `run-div-reference.sh`. The reference archive is used to
test rejection of a competing provider; it is not linked into the
Forge candidate.

The Forge-only coalesced object and freestanding final test program
have no undefined symbols. The linked next_guess-to-u256-shift call
survives. All 84,716 binary128 inputs match the independent integer-ratio
oracle. Omitting .01 leaves 19 unsatisfied symbols; the no-provider and
competing-LLVM controls refuse before a candidate can pass.

Exact Nov 9 x86-64 musl backend:
`ccb8da237df4d37a1d2b5d8f584e94823f48b780220af354aa8b18ad1abf7221`.
Forge-only coalesced object SHA-256 (pinned rust-lld, GNU objcopy 2.44):
`fb161977eb4400b14df802b4b17cdde31db418635766dda32287982644675d4d`.
Linked test SHA-256:
`5867eaa5b6882335cbbb53bcdc305c0d5bf86f9d4ee320636290d64d2002e8a1`.

This qualifies the selected Div provider, not the compiler-builtins
archive: the original .12 primitive still emits the V128 call and its
five inbound sites retain the original ABI. An archive integration
must reconcile those exact callers before emitting an archive.

### Original core primitive to provider

`primitive` extends the selected-closure diagnostic with the exact
`.12` core `<f128 as Div>::div` definition. Its one-block MIR must be the
direct division of its two input locals and return that result. Its
selected ABI and the original weak `.06` provider now both use four
I64 argument lanes and two I64 result lanes. Forge IR must contain one
direct call; the selected native ELF must define only the primitive
and have exactly one unresolved `__divtf3` text relocation.

`primitive-objects` adds one separately named primitive object to the
private numeric witness. `run-original-div-primitive-numeric.sh` links
the 12 Div objects and that real primitive, without LLVM. Only the
test entry names are renamed in copies of the objects, so all vectors
enter the primitive before reaching the reviewed Div provider. It
preserves the native relocation and rejects missing or competing
providers. All 84,716 independent vectors passed.

Exact Nov 9 x86-64 musl backend SHA-256:
`3f7c8e2ad3f4c6b625adbcac642d0f38c7557201830193d828b69fedb80a0e28`.
Primitive object BLAKE3:
`d437e4bcf2c98b7c6dbc2dc6fb9b8c458e75c6744a71180b049915d1cccd1a3b`.
Forge-only final test SHA-256:
`42dfc40e160acb2d4acf2728255477a6624f656a155c3153f1d6916b7d00ac32`.

The primitive-to-provider edge is verified. The five inbound calls
from four bodies are not switched by this diagnostic. Default and
ordinary staged refusals remain in place; no archive is emitted.

### First dependent caller: original Pow

`pow-original` reproduces the exact typed Pow graph (eight nodes, nine
direct edges, two binary128 operations) in the original 16-CGU input.
The `__powitf2` root is weak in .13; its hidden wrapper and local worker
are in .15. The worker calls the verified .12 Div primitive at bb8.
The two multiply calls at bb3 and bb7 target the original .12
`<f128 as MulAssign>::mul_assign`, not a two-quad scalar multiply
function. Its Rust ABI is mutable f128 pointer, one scalar f128,
and the implicit caller-location pointer, with a unit return. Preserve
the pointer, location and in-place store when adding its integer-lane
path. The worker's signed exponent stays i32. The integer abs_diff
dependency traverses .01 and .02; of seven local wrapping_sub copies,
the .02 body retains its own local copy.

The census is diagnostic only and conflicts with numeric object export.
It proves actual original inputs for the next Pow change, not a linked
Pow candidate. The pinned backend SHA-256 is
`061dfaf7d7d846f5323689f00ee56c1ae958a02940e96eaeb13f6bba31a1385e`.

### Original in-place multiply primitive

`mulassign` emits the selected .12 `MulAssign` to memory and checks the
one direct relocation to the actual weak Forge .12 `__multf3` owner.
It requires the exact in-place multiplication and unit return MIR.
Calling-convention lowering replaces only the direct f128 operand with
two integer lanes; both pointer slots retain their original positions
and attributes, including the implicit caller location. `mulassign-object`
writes one explicitly requested scratch object; ordinary modes remain
unchanged and no archive is emitted.

Replay the independent 140,826-product oracle through the native
in-place operation using `../asterinas-binary128-mul-oracle/run-original-mulassign.sh`
on Alpine, with the selected object, the checksum-pinned isolated
Forge Mul object, and the pinned vector file. No LLVM is linked.
The test verifies the updated 16-byte value, adjacent canaries,
unchanged location data, and missing-provider rejection. All cases
passed. The isolated Mul object uses the pinned source through the
separate reviewed isolated path; this does not qualify its full
original-CGU closure, the native Pow worker, or the archive.

Backend SHA-256:
`693dff5238ca956a7c4224a71469e04f2e9876723fa32c51a1d464b6d1257372`.
Native MulAssign SHA-256:
`cd40429c8f78d1e6ae8f29096c4951f17fe15bafea226f530b0cd4e0860957a1`.
Pinned Alpine linked numeric test SHA-256:
`87a334d717b52f8998791a69ec0759753d74ed8a6905929301d38a651f814fda`.

### Linked native original Pow

`pow-stage` selects the original .13 weak root and .15 hidden wrapper and
worker, preserving the signed i32 exponent and the two-limb binary128
argument and result. The worker must call the verified original Div at
bb8 and the verified in-place MulAssign at bb3 and bb7. The staged native
objects retain the original integer abs_diff dependency, too.
`pow-objects` emits only four private witness fragments (.13, .15, plus
the integer helper owners .01 and .02). The default and ordinary staged
refusals are unchanged.

On pinned Alpine, run `run-original-powi-numeric.sh` with the private Pow
witness directory, the verified `primitive-objects` Div directory, the
standalone original MulAssign object, the checksum-pinned isolated Forge
Mul provider, and the pinned Pow vector file. It rejects absent Pow,
missing Mul/Div, and competing LLVM providers, and checks final native
calls before running. All 44,560 independent cases passed with no LLVM
linked. The test does not qualify the full original-CGU Mul closure or
the other four original Div call sites, and emits no archive.

Exact backend SHA-256:
`9c92ab738823f5e91ba5760e1a7b057391408ac18c0702464fa393f3faff616f`.
Linked Pow test SHA-256:
`cfe8ed1a3afbd5b77a413285ad0042e3cacd3dd9890bc6d186a6e5dcd7da30cb`.

## Original nearest-even rounding callers

Replay `audit-original-cgu-div-ir.sh CAPTURE SCRATCH BACKEND CHECKER
rint-owners` with the pinned Nov 9 input. The exact original typed graph
has 22 instances, 22 ownership records, 28 resolved direct call sites and
three additional f128 binary-operator sites (the verified Div body is
a separately checked leaf). The runner checks the exact ABI and graph
digest and requires an empty output directory apart from its logs.
`rint-owners-naked` refuses outside the staged Div proof, and ordinary
default and staged refusals are unchanged.

The weak `rintf128` (.13) and `roundevenf128` (.06) exports converge on
libm's .08 wrapper and .07 `rint_status::<f128>`. Resolve the concrete
`[f128]` instance, not the definition hash alone: other float widths
instantiate the same generic function. The status return is an indirect
32-byte object aligned to 16, with a binary128 value at 0 and one status
byte at 16. Its exact core calls are:

| Operation | Owner | Instance ID (core crate) | Status blocks |
| --- | --- | --- | --- |
| Div | .12 | 13207065961367959220 | 0 |
| Add | .12 | 13232184085885024236 | 8, 14 |
| Sub | .12 | 1277883460860769509 | 10, 12 |
| PartialEq::eq | .03 | 12164383975485113450 | 15, 21 |

The real .07 force-evaluation closure is local and has a RustCall
argument. The aggregate constructor is hidden in .13. Preserve both in
native integration, including field-level bridge behavior. Qualify the
original Add/Sub/PartialEq primitive routes and the exact constant and
caller-location data rather than flattening the algorithm into an
integer rounding substitute. Then link only audited native providers
and run `../asterinas-binary128-trunc/run.sh` in `rint` mode. The
LLVM reference passed 395,220 cases per entry and all four negative
controls. This checkpoint qualifies the graph and independent
reference only, not a native rint object, the archive or a guest.

### Tracked Add/Sub primitives

`rint-arith` checks the native definitions in memory; `rint-arith-objects`
writes exactly the two private numeric witness objects. Both require the
unchanged rint typed-graph and staged Div checks. The weak original
`__addtf3` and `__subtf3` owners are .09 and .01 respectively, not the
LLVM reference's .11 and .10. Each original .12 Rust body uses its exact
one-operation MIR. It receives four integer limbs and the unchanged
tracked location pointer, returns two limbs, and emits exactly one
native relocation to its selected C root. The C helper receives only
the four limbs. No different operation or provider is admitted.

Use `emit-quad-add.sh` mode `sub` to reproduce the previously qualified
two-root Forge provider. Generate the addition and subtraction corpora as
in the companion README, then pass the witness directory, exact Forge
provider, both vector files, pinned LLVM reference, pinned linker, and
fresh output directory to `run-original-rint-arithmetic.sh`. The
candidate link gets no LLVM input. The script checks exact relocations
and symbol ownership, rejects an explicit second provider, and requires
the missing primitive and missing provider links to fail independently.

On pinned Alpine each original Rust primitive passed 108,143 independent
cases. The caller-location bytes and adjacent sentinels were unchanged;
separate LLVM reference links through the same original Rust symbols
also passed. The Forge-only Add/Sub ELF SHA-256s respectively were
`ddde3ae5e078cdc8fbdd7a695beb59ed1014f2aa983f8457402acde5d99c382f`
and `7b6ed41f8b49e448c6e0b72b72fa466d1d42ca83d4d8a59121db22eb5454010f`.
These are isolated linked witnesses, not the full original Add/Sub
CGU provider closures or a native rint object. The remaining arithmetic
primitive for rint is the exact .03 pointer-input PartialEq calling the
weak .04 `__eqtf2` provider, followed by the rint caller/result integration.

### Original pointer-input equality

The next selected leaf is the actual hidden .03
`<f128 as PartialEq>::eq`, with two 16-byte-aligned read-only quad
references and an unchanged byte-bool result. Its exact MIR loads the
two referenced scalars, then compares them. The selected Forge body
passes the four value limbs to the actual weak .04 `__eqtf2` and compares
the signed word result with zero. It does not replace the operation
with raw bit equality (which would mishandle both signed zero and NaN).

Run `rint-eq` for the in-memory object audit or `rint-eq-object` for
the private `eq-03.o` witness. Both require the staged Div proof and
unchanged rint census. Run the comparison oracle's `emit-cmp.sh` to
rebuild the already qualified comparator object, then use the
companion `run-original-eq.sh`. The reference link is separate; the
candidate gets only the selected native Rust and Forge C providers.
The fixture verifies both referenced inputs and their guards were not
modified, and tests the real signed-zero and NaN behavior.

All 460,304 cases passed through the original pointer-input Eq on
both the Forge-only and pinned LLVM reference links. Both omissions
and a second provider were refused; an inverted expectation failed
on execution. The Forge ELF digest is
`d6f65de446327099e2d27a790e639ca359bb5cfbc57bb85608888661ffc916a9`.
This qualifies the last arithmetic leaf required by rounding, not the
original `rint_status` callers, full archive, or guest.

### End-to-end original nearest-even rounding

`rint-stage` compiles eight original CGU subsets in memory with the exact
22-instance, 28-edge ledger pinned before selected lowering. Only direct
binary128 slots use two integer limbs. The status return stays indirect
(32 bytes, 16-byte alignment, quad at byte 0 and status at byte 16).
The local RustCall closure and hidden `FpResult::new::<f128>` are linked
from the original .07 and .13, not replaced. Div, tracked Add/Sub, and
pointer-input Eq resolve to the previously qualified native providers.
The script checks the native object and import ledgers. The object flag
without the original staged proof is refused (`rint-stage-naked`).

Replay `rint-objects` for its private witness, then put the independent
`primitive-objects`, `rint-arith-objects`, and `rint-eq-object` replays
under one private root. In the same root, use `emit-quad-add.sh` in
`sub` mode with output `addsub/` and the comparison oracle's
`emit-cmp.sh` with output `cmp/`. Invoke `run-original-rint.sh` with
the `rint-objects` directory, the provider root, the pinned reference
archive and linker, and a fresh output directory. The pinned backend
SHA-256 is `44cbbdec1d3234dabbd9fb08b2bcb6bc78a3ddfe8378528cbe78f602750c208b`.

The native link has one provider for the shared .14 u128 shift; both
copies of its nonrelocating machine code must match and linking both
must fail with an explicit duplicate-symbol error. Removing the Rust
Div leaf, the Rust Eq leaf, the C Add/Sub provider, or the C comparator
leaves its expected unresolved symbol. The candidate includes no LLVM
archive, bitcode or fallback; LLVM runs only in the separate reference
link. Both ran 395,220 cases per entry through `rintf128`,
`roundevenf128` and the hidden status root. Wrong tie, status slot,
limb order, and missing-provider controls failed as expected. Native
executable SHA-256:
`ef1121428086575b1b1c242d7bc0dab274be0f9cd6865ae5e1791bef22e5e029`.

This is a pinned nearest-even rounding proof, not a dynamic rounding
mode or hardware exception test, full archive acceptance, or a guest
boot. Production/default admission is unchanged.
