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

Backend SHA-256: `9fc41eb75f64b5056e46dfd16f20108fb40844f02abbdd8452508e2fa4826d42`.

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
