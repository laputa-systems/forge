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

Backend SHA-256: `49bf1b0019550c223cf2754431df64ebbc4bc166cf5302e32652877075e20255`.
