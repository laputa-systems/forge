# Original binary128 complex division, first native boundary

Replay `complex-owners` with
`../asterinas-binary128-add-oracle/audit-original-cgu-div-ir.sh`,
using the pinned November 9 OSDK capture and current backend. The
69 typed instances and 138 direct edges include both original .06
Div calls, at blocks 19 and 25. Both the public `__rust_divtc3` and
the exact generic worker use the original Rust sret pointer and four
binary128 arguments. The hidden result is a 32-byte, 16-byte-aligned
`Complex<f128>`: re at 0 and im at 16. It is not the rounding status
aggregate. The integer-slot physical ABI spills the last three limbs
onto the stack; it does not group arguments as C structs.

Run `run-reference.sh` with the pinned LLVM builtins archive, pinned
linker and a new directory. The exact public reference matches
58,000 independently rounded small rational pairs at varied scales
and seven explicit signed-zero/subnormal/infinite/NaN cases. The raw
receipt also captures 16,000 differential-only pairs without claiming
an independent oracle for them. Component swap, spilled limb swap
and missing provider fail. Receipt SHA-256:
`0c2e5536c8ece29d98fdb15b4e2b3db1f8482a9bb0f9ecd1726f373a3da13a1c`.

`complex-constructor` writes only the actual original .08
`Complex::<f128>::new` witness (`complex-new-08.o`). The selected
one-expression Rust MIR preserves the original sret pointer and
both quad fields. `run-constructor.sh` links the native object and
pinned LLVM reference separately. Each passed 65,792 exact payload
pairs, rechecking both guards, argument storage and returned pointer;
the swapped results and omitted owner fail. The Forge executable
does not link LLVM.

`complex-stage` then compiles all four original .06 owners
(the weak public entry, wrapper, worker and its local RustCall
closure) in memory. It verifies exactly two native Div, four Add,
three Sub and twenty Mul edges from the real worker. The native
boundary object still imports 15 symbols. The constructor witness and
this boundary neither qualify the imported classification/scaling
closure nor run a Forge complex quotient. Default admission and
shipped-artifact backend are unchanged; no archive is emitted.

Replay `complex-cmp` to isolate the four Rust comparison and
classification leaves in the sealed graph. They use the original weak
CGU comparator identities, four integer argument limbs and a full signed
word return. Their Rust boundary is either one scalar input (two limbs) or
two aligned shared references; each returns a byte-sized Boolean. The
fixture links the selected objects with `../asterinas-binary128-cmp-oracle/emit-cmp.sh`'s
exact comparator object, without an LLVM provider. Run
`bash run-cmp.sh WITNESS_DIR CMP_OBJECT NEW_OUTPUT` for the independent
bitwise oracle and the swapped-classifier and omitted-provider controls.
The native probe passed 262,512 pairs (six independent checks per pair),
including signed zero, infinities and one-hot NaN payloads. Both negative
controls failed as expected. The original weak comparator owners are
`.15 __netf2`, `.04 __eqtf2` and `.12 __lttf2`; the isolated comparator
object is a test link, not a replacement for those original owners in a
future full archive. Next qualify the original .09 scaling closure,
retaining its six MulAssign and two Mul routes, then link the quotient.
This is not the full native quotient or full archive.

Current backend SHA-256: `30d44b76654195140e0dcdadd23638217b34d055736c41878339e11d2701228f`.

## Scaling oracle

Run `sh run-scale-reference.sh PINNED_ARCHIVE RUST_LLD NEW_OUTPUT`
on Linux x86-64. The exact LLVM-built original generic
`scalbn::<f128>` is defined in reference CGU .01 (the Forge owner
ledger records .09). A separate integer-significand oracle checks
262,694 finite, zero and infinite inputs with exact ties-to-even,
including gradual underflow, rounding back to normal, overflow,
both signed zeros, and extreme signed i32 exponents. Another 5,600
one-hot NaN payloads are captured raw for differential testing,
not claimed by the independent oracle. The exponent off-by-one
control is rejected and omitting the original provider fails to link.
Nothing here qualifies native Forge scaling.

`complex-scale` replays the pinned Forge owner ledger and compiles the exact
original .09 `scalbn` root in memory. It checks two integer limbs plus one
i32 exponent into a two-limb result, the six tracked MulAssign and two
tracked Mul routes, an exact owner, and the produced object and import
digests. The four remaining imports are the original `from_parts`,
`MulAssign`, `Mul` and `i32::max`; the optimized object has no panic import.
The mode does not write or link the witness. The next gate is a native
closure, paired to the pinned reference above.

### Native scaling link

The `complex-scale-objects` replay builds the same .09 root plus the original
hidden providers from .00 (construct and reinterpret), .01 (tracked
`CastFrom<u32> for u128` and its `CastInto` leaf), .03 (signed `i32::max`),
and .14 (unsigned `BitAnd`, `BitOr`, and `Shl<u32>`). The other
`CastFrom` monomorphization in the owner ledger is not part of this closure.
Only private constants may accompany these definitions. The combined objects
leave precisely the two previously qualified tracked arithmetic imports.
The emit is for a private link witness, not a compiler-builtins archive.

Replay `mulassign-object`, `fmod-mul`, and the existing
`asterinas-binary128-mul-oracle/emit-mul.sh` against the same pinned capture.
Pass the five-object `complex-scale-witness` directory, `mulassign-12.o`,
`fmod-mul-witness/mul-12.o`, `forge-quad-mul-probe.o`, and pinned `rust-lld`
to `sh run-scale-native.sh`, followed by a fresh scratch output directory.
The runner links only native Forge implementations and a freestanding
integer-only C driver; it rejects a wrong exponent or missing multiply
provider or the original .01 cast. The reference runner remains separate.
The native link passed all 262,694 independent scaling checks and matched
the pinned LLVM receipt bit-for-bit on all 5,600 raw NaN outcomes. This
qualifies scaling only, not complex division or the full archive.

## Remaining scalar dependencies: reference gate

`sh run-scalar-reference.sh PINNED_ARCHIVE RUST_LLD NEW_OUTPUT` links the
actual original LLVM-built `Float::abs`, `Float::copysign`,
`Float::is_finite`, `fmax::<f128>` (.04), and `ilogb::<f128>` (.11)
using the same pinned archive and linker as the scaling check. The
integer fixture checks all five over 197,380 input pairs, including
each 15-bit exponent, every one-hot fraction bit, signed zeros,
infinities and both NaN signs. When both fmax arguments are NaNs the
independent gate checks the NaN class only; the 129 payloads are
recorded for a separate exact comparison. Their SHA-256 is
`9f877946bbff813d345881067e9daf648cc3dd67c36642ab7cdaf348219ad37c`.
The wrong-sign fixture exits 7, and removing the archive leaves all
five original symbols undefined. The link has no unresolved symbols,
interpreter, or SIMD/FP register use. This is the reference gate, not
Forge qualification for these five functions.


### Native sign owners

Replay `complex-sign` at the same sealed capture. It emits only
`complex-sign-00.o`: the two original hidden .00 Rust trait entries
and their two original local core methods. The quad sign intrinsics
preserve the integer transport selected for these scoped bodies.
No provider, data, or assembler substitution is used.
`sh run-sign-native.sh SIGN_OBJECT RUST_LLD NEW_OUTPUT` verifies
the exact private native link against 197,380 independent bit-pattern
pairs, including signed zeros, infinities and NaN payloads. Wrong sign
and missing original owner controls fail; the native link has no
unresolved symbols, interpreter or FP/SIMD register use. This does
not yet qualify finite, fmax, ilogb, or the complex quotient.

### Original finite and max, Forge-only

Replay `complex-finite` at the same sealed capture. The private
`complex-finite-00.o` contains the original hidden `Float::is_finite`,
`fmax<f128>`, `Float::is_nan`, and `Float::canonicalize` owners, plus the
original local core `lt` and `is_nan`. The four imports are exact:
`Float::abs`, the original tracked `Mul`, `__lttf2`, and `__netf2`.
Canonicalization retains the original multiply and caller location.

Run `run-finite-native.sh` with the private object, the original sign
witness, the emitted Forge comparator, `fmod-mul-witness/mul-12.o`,
the emitted Forge multiply provider, the pinned `rust-lld`, and a fresh
output directory. This links no LLVM objects. The independent oracle checks
197,380 pairs, and the 129 both-NaN outputs match the pinned LLVM bytes.
A flipped finite expectation fails, and missing comparison, tracked Mul,
or multiply providers each fail to link. The static executable has no
undefined imports, interpreter, or vector/FP registers. Exact executable
SHA-256: `9ea53e16373e15336f01a1e5726abe904878ad5f0d8de0c3fa46ca96bd9f46a3`.
Both the naked and mixed finite audit modes refuse before emitting a witness.
This does not qualify `ilogb`, the complex division root, or any archive.

### Original exponent-helper staging

The sealed Nov 9 replay mode `complex-ilogb` lowers the original `.12`
`ilogb<f128>`, its same-CGU `read_volatile::<f64>` and `align_of::<f64>`,
and three original `.00` helpers (trait and core `to_bits`, and `ex`).
The exponent call wire is two integer limbs to an i32. Before optimization
the two original force-evaluation calls still enter the one eight-byte
volatile load; the ordinary F64 representation was sufficient here, so
there is no new floating-point ABI rule. The optimized ELF retains imports
for both UB checking and the volatile precondition. No source safety checks
were stubbed or disabled.

The original ELF definitions and import frontier are checked in memory.
The `.12` object is 7,944 bytes; its ten imports include both `.00` float
traits, the integer shift/comparison helpers, and both volatile safety
checks. The `.00` object is 5,200 bytes, importing the exact u128-to-u32
cast and u128 shift. All rows, object digests, and volatile evidence are
sealed by the replay receipt. Naked and mixed modes must refuse before the
complex census. No objects or archive are emitted. The pinned scalar LLVM
reference still passes 197,380 checks, but the Forge exponent path and the
full quotient have not yet been run natively.

### Original exponent-helper native proof

The separate `complex-ilogb-objects` replay closes that frontier with 22
additional exact Rust providers, keeping all nine original CGU groups.
It includes the actual alignment and language-UB checks and the original
formatting path to the non-returning trap. The private output is nine
individual objects, sealed in `ilogb-native.sha256`; the audit refuses a
request to emit them without the pinned exponent stage.

Run `run-ilogb-native.sh PRIVATE_OBJECTS PINNED_RUST_LLD NEW_OUTPUT` on
those objects. No LLVM object is linked. Two fresh replays give matching
object hashes and the same executable hash. The independent integer
exponent oracle passes 197,380 inputs (including all exponent fields,
all subnormal leading-bit positions, signed zeros, infinities and raw
NaNs), an intentionally wrong exponent returns 10, and removing the
provider CGU leaves the real volatile precondition undefined. The final
ELF is static, has no unresolved symbols, and uses no SIMD/FP registers.
This qualifies the original exponent helper, not the integrated quotient
or the full archive.

### Original complex quotient: private native replay

`replay-native.sh OSDK_CAPTURE FORGE_BACKEND CHECKER RUST_LLD NEW_OUTPUT`
uses the pinned Alpine/Nov 9 environment and original OSDK capture. It
collects 42 sealed Forge-built objects, including the original weak
`__rust_divtc3` from CGU .06 and the original hidden infinity trait
wrapper calling its CGU .00 local helper. The existing default refusal
still emits no compiler archive. The private output mode is separately
guarded and stops after the original owner, call and object checks.

For the test link only, the runner reconciles three redundant whole
inputs and localizes eight overlapping hidden definitions after comparing
the exact code and relocation records. It checks the sealed 39-object
manifest and refuses duplicate globals. The final static x86-64 link
uses the freestanding C/assembly test harness and no LLVM-built Rust
provider objects. It rejects a missing original exponent provider,
checks that the swapped-result and swapped-stack-limb controls both
return 33, and compares the result receipt to pinned LLVM. The receipt
covers 58,000 independently checked finite quotients, 7 special cases
and 16,000 raw differential pairs.
The native executable SHA-256 is
`9c9226bb1996751d54684a4bb20b1de120719f9b87002600f5a6b081f4c2c0d5`.

This is a test of the original quotient and its private link closure.
It does not qualify the original full archive or an Asterinas guest.
