# Exact comparator stage: shared incoming ABI boundary

Pinned Nov 9 OSDK argv SHA-256 `f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c`.
The prototype against `baa50844` passes the existing 32-node/47-edge
typed comparison manifest and all 16 original Rust/weak C owner
checks from `64261f60`, then fails before original-CGU IR acceptance:
adapting the whole traced closure would change the ABI of
`core::f128::to_bits`, which is shared outside comparison. No archive,
object, fallback, default or runtime change is admitted here.

First observed unreviewed edge: `.00[Internal] f128::is_sign_negative`
to `.00[External] f128::to_bits` (direct Rust scalar f128 argument and
u128 return, both size and align 16, no unwind; typed identity
`487512371845802820:18445420168947002041 []`). The compiler's direct-call
inventory found these six concrete incoming sites:

| CGU | Caller | MIR block | In compare closure |
| --- | --- | --- | --- |
| .00 external | `<f128 as Float>::to_bits` | bb0 | yes |
| .00 internal | `f128::is_sign_negative` | bb0 | no |
| .03 external | `<f128 as FloatPrimitive>::to_bits` | bb0 | no |
| .05 external | `core::intrinsics::copysignf128` | bb0 | no |
| .05 external | `core::intrinsics::copysignf128` | bb1 | no |
| .15 external | `sub::__subtf3` | bb0 | no |

Zero unclassified calls within scanned, MIR-available `InstanceKind::Item`
mono bodies does not imply coverage of non-item machine calls or data
references. Inbound no-output stderr SHA-256
`9e9723a9bd910f6273d3c653fa6fe6ab598266796128350272b23c7be1b7bf8c`.
Concrete edge replay stderr
`a44005c61baf245b571b49c019d5e7d40b1772fb7c30886aca5d08d995e0496a`.
Typed inventory stderr
`7f05732d6ae108d93b896472cff7cf5e77719a8bde36cc824abfc1ae4b23c8a2`.
Unselected normal and staged stderr reproduce the earlier byte-identical
`cbrtf -> __addsf3` and `.13 cmp::<f128>` refusals, respectively.
No compiler or provider binaries are part of this receipt.

The pinned core implementation is a same-width transmute. The concrete
libm trait method forwards to it; the signed method additionally applies
the same-width u128-to-i128 projection. This supports investigating six
specific worker sites: cmp bb1/bb2 and unord bb1/bb2 (unsigned) and
cmp bb14/bb15 (signed). Require exact normalized MIR, typed slot and
owner proofs before substituting raw limbs at those sites. The replacement
must be recorded as typed-call-to-bit-transport, not counted as an
unchanged native edge; preserve original weak owners, wrapper edges and
unselected .00 signatures. Keep mandatory archive publication refusal
pending actual native provider evidence. The standalone worker ABI proof
`bf70eb37` is not an archive input and does not close this gate.
