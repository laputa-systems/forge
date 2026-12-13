# Original-CGU binary128 comparison staging proof

Review-only experiment atop `baa50844`. The legacy default and existing
unselected staged path are unchanged. `FORGE_STAGE_PINNED_QUAD_CMP=1`
and `FORGE_STAGE_PINNED_QUAD_CMP_BIT_TRANSPORT=1` together require the
existing trusted x86-none build-std scratch admission; even if all
CGUs compile, this experiment is forbidden to publish an archive.
It does not import the standalone comparison object.

The exact shared inbound receipt is `ad0ef446`. Keep the shared .00
`f128::to_bits` and trait lookup definitions and all unselected callers
unmodified. Verify their pinned source and normalized projection MIR:
a one-step scalar transmute, one unsigned forwarding call, two signed
forwarding calls with an integer temporary, and the single same-width
integer signed cast. Reject changes in body parts, can-unwind behavior,
typed slots and normalized instance/edge identity. Only cmp bb1/2/14/15
and unord bb1/2 consume that proof and emit the same bits in the existing
integer carrier. All six sites must be consumed exactly once in original
CGU .13; the four unsigned and two signed sites are not runtime calls.

Wire only the 16 exact original owner Instances. The .13 cmp and unord
workers retain their one-byte Rust enum/bool results; seven original
external Rust wrappers retain their result and linkage; seven weak C
entrypoints remain in their original five distinct CGUs.
Exact local or cross-CGU declarations, links, no-unwind contract and the
14 directly routed edges were checked before and after existing
whole-input helper prelegalization (32 typed nodes and 47 input call
edges). No unselected ABI or generic import changes.

Reproduce in pinned Alpine using
`tests/asterinas-binary128-cmp-oracle/run-original-cgu-stage.sh CAPTURE PRIVATE_ROOT BACKEND CHECKER MODE`.
The exact backend SHA-256 is
`49676dd36f3e59f0fb928f024250f5955df934872c296467ae068fbf11caafd1`.
It was built with the existing trusted Nov 9 stack-probe checker BLAKE3
`c5cbe8bd1f5371eae1052eaac50cdfc9dacbef3f3cd5a52f36bf6ae3173eaa00`.
The launcher pins capture argv/env and backend identity and requires only
stdout/stderr on refusal.

| Replay / control | Diagnostic stderr SHA-256 |
| --- | --- |
| Selected .13 owner/IR proof passed; first native error .14 quad division | `2727bd8f8d6d3765689fb2491048583775c2786aad71962eb05baca1f0d19633` |
| Identical selected backend repeat; first native error .15 quad power | `b0b3f054fc72df4e19823b64537e64f3df7f9676033dc5a78cfc44c2d9bce86b` |
| Legacy default `cbrtf -> __addsf3`, byte-identical to antecedent | `29210e15ca96b0ff5c388cb526fe5c09026614ba98c1faabaaaaeb29a53c16f5` |
| Unselected trusted stage .13 cmp refusal, byte-identical | `a8e89dcd468691980c081ab97e752cb5103feb8e241f57f37534538baef408e3` |
| Forced single CGU, wrong original owner refused | `c66e52a8076adc8e3564f3bac1f9bc5cecc00f92b5b0e8cf1b7203e13aec1d05` |
| Changed comparator source in a private read-only overlay refused | `8bbd65a29a36f24e58d6984cd56e007de78e3a56c09394e26502ca094a0fa02a` |
| Wrong trusted checker refused | `6976aaedd4971d7853ead4dbe15fc26cb6ff0313165506fe51774437a66b9801` |
| Scratch-only mutation selects unsigned projection at signed cmp bb14; typed site refused | `9d3aa4a2b647a42e93a52e6ee0cd28a6f5b53a10697a7f95e3ea6a3805c35dd8` |

The orphan bit-transport flag and the projection flag combination
outside trusted stage each refused with no output. The first reported
later native failure depends on the original CGU scheduler. There is
no full runtime archive or final weak-provider link proof here.
`bf70eb37` proves the independent standalone private worker ABI only,
not the staged archive or linked objects of this experiment.
