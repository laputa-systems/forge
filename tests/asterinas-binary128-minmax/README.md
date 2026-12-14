# Pinned ordinary binary128 fmin/fmax
Only the ordinary numeric `fminf128` and `fmaxf128` exports are covered,
not the IEEE minimum/maximum or minimumNumber/maximumNumber variants.
The independent oracle compares integer order keys and quiets the selected
NaN, retaining payload and sign. For mixed signed zero, the pinned minimum
chooses the right argument and maximum the left. A wrong signed-zero
preference and wrong both-NaN preference must fail.

`run.sh NEW_OUT PINNED_RUST_LLD PROVIDER...` checks each actual export on
1,000,400 pairs, all cross products of 20 edge encodings plus four
broad/biased and one neighboring encoding pairs per deterministic draw.
The pinned LLVM archive SHA-256
`dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a`
passed (static ELF SHA-256
`9a3ae590e922f56df154a2789e34872ff25d51ccf6418a5064e2e749b2674d00`).
The preserved map shows weak `fminf128` in .00 and `fmaxf128` in .07,
and comparison/NaN/canonicalization dependencies `__lttf2`,
`__unordtf2`, `__multf3` in this executable.
This LLVM reference is not a Forge provider proof. A Forge candidate,
if separately qualified, must pass with no LLVM archive at link.

## Scoped Forge witness

`emit-quad-add.sh CAPTURE NEW_OUT BACKEND minmax-inventory` emits no
artifact and reports 13 typed nodes, 14 resolved calls, three primitive
operations and two typed constants/caller rows. `minmax-object` emits one
scratch object with exactly the two roots and imports
`__lttf2`, `__netf2` and `__multf3`. The guard pins each primitive's
typed instance and exact source. Local read-only data is limited to the
`float_traits.rs:251:9` caller location: the pinned LLVM .04 native
canonicalization body references the same record and path. No broader
binary128 or libm scope is enabled.

`run-forge.sh NEW_OUT RUST_LLD MINMAX_OBJECT CMP_OBJECT MUL_OBJECT`
pins all three object digests and requires the direct-map providers.
The Forge-only candidate passes the same 1,000,400 pair oracle per root
and controls (positive ELF SHA-256
`5eaf9b13656267eb7fe388a23d87f38b0bacda5174ad598ca9d57c04093e6ab1`).
The independent archive-native checker passed both roots, 62 reachable
functions, with the two previously qualified provider objects.
`minmax-missing-scope` and `minmax-conflict` reject without an artifact.
This does not qualify the complete runtime archive or a guest build.
