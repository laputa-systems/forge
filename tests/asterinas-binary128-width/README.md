# Pinned OSDK quad width conversion references

This freestanding integer oracle exercises the exact Nov 9 Asterinas OSDK
LLVM-built `compiler_builtins` archive, not equivalents recompiled from
small Rust stand-ins. The linker map identifies each public wrapper and the
original internal wrapper. Soft-float is explicit: binary32 and binary64
inputs use the integer argument register, binary128 input uses low/high
RDI/RSI, and the quad result appears in low/high RAX/RDX.

```sh
sh tests/asterinas-binary128-width/run.sh "$ROOT" llvm \
    "$EXACT_OSDK_LLVM_ARCHIVE" "$PINNED_RUST_LLD" "$NEW_OUTPUT_PATH"
```

| Exact root | Independent vectors | Archive wrapper → typed implementation CGU |
| --- | ---: | --- |
| `__extenddftf2` | 90,424 | .06 → .01 |
| `__extendsftf2` | 68,746 | .07 → .01 |
| `__trunctfsf2` | 267,028 | .12 → .04 |

Widening tests cover every source exponent with signed finite/special
patterns, every leading-bit width of source subnormals, and seeded
arbitrary inputs. The pinned helper preserves both quiet and signaling
NaN payload bits on widening. Narrowing sets the quiet bit, retains the
truncated payload, and is tested at both ties-to-even parities, adjacent
binary128 inputs, signed zeros, all binary128 exponents, destination
subnormal and overflow boundaries, and seeded random patterns. Those NaN
bits are reference behavior, not an assertion about universal IEEE 754
payload selection. A mutated widening oracle that quiets signaling NaNs,
a mutated narrowing tie rule, and links with the provider absent all fail.

The exact rustc is `5b7b37aefcb5b2fba3c2392bc9065b9e4602d494` on
`x86_64-unknown-none`. The runner pins the complete reference rlib and
musl rust-lld. On a non-musl developer host `RUST_LLD_LAUNCH` may use a
loader adapter that executes that exact linker. The LLVM baseline does
not qualify any candidate Forge object, broader cast, archive or guest.

## Exact isolated Forge code generation

```sh
bash tests/asterinas-binary128-width/typed-inventory.sh \
    "$EXACT_OSDK_CAPTURE" "$NEW_CAPTURE_OUTPUT" "$FORGE_BACKEND" "$ROOT" --native
CANDIDATE="$NEW_CAPTURE_OUTPUT/forge-quad-width-probe.o"
sh tests/asterinas-binary128-width/run.sh "$ROOT" forge \
    "$CANDIDATE" "$PINNED_RUST_LLD" "$NEW_ORACLE_OUTPUT"
python3 tests/asterinas-binary128-width/audit-data.py "$ROOT" \
    "$EXACT_OSDK_LLVM_ARCHIVE" "$CANDIDATE"
sh tests/asterinas-binary128-width/trap-control.sh "$ROOT" \
    "$CANDIDATE" "$PINNED_RUST_LLD" "$NEW_TRAP_OUTPUT"
```

Omit `--native` for the typed readout only or replace it with
`--source-negative` to exercise the canonical-source guard. New
native admissions apply only to the three exact roots, each with its
own sealed DefPathHash/Instance/FnAbi and complete data receipts.
The widening and narrowing ABIs use distinct root shape
checks. Both widening roots reach the localized `unchecked_shl`
precondition; narrowing reaches `unchecked_shr`. The pinned
upstream panic boundary uses the same compiler locality predicate as
the existing backend call path; no upstream panic or LLVM provider is
loaded.

| Root | Typed bodies / ordinary edges / intrinsics / upstream boundaries | Object SHA-256 | Sole-provider ELF SHA-256 |
| --- | --- | --- | --- |
| `__extenddftf2` | 32 / 53 / 1 / 1 | `c1a244e16f421926071b0f48eae68ebf01a23fb0bab6a9f5499c5ecfa2be4024` | `8fa49ec097167a1f5494c3e1f96357c3dd0c75fb2216acc3f2324f0ae69a9625` |
| `__extendsftf2` | 31 / 53 / 1 / 1 | `4b1c43fc3cef20a147e737e0f23f9e2cdc9fabcdb364bb6534378dc55c0e5783` | `95219b7e5e2991e9e029634aa6bc7294b29b29901986e7db942b82831cb9a2f6` |
| `__trunctfsf2` | 41 / 79 / 0 / 1 | `0a5108713e9794a1d4af71a906ffd4c95d4f5125a52c1a4e4616896171a94a68` | `5ee1d4904dd234353f8218ad4df46b4a9e5866e57b2a70ad3a2f58afc5fbf64a` |

Two captures of each root produced byte-identical object and link
outputs, with all vector and negative-oracle checks repeated. No
undefined symbols or vector-register instructions were observed in
the isolated providers. The emitted-symbol and missing-provider
checks prove that the LLVM rlib is not a link input in Forge mode.

Independent ELF relocation walks match all caller location identities
and the exact 185-byte panic diagnostic. Reachable LLVM/Forge sections
are 39/39 (double-to-quad), 38/38 (single-to-quad), and 67/68
(quad-to-single). The one extra Forge data section is the same exact
trunc.rs:23:22 duplicate as quad-to-double. Both widened roots have
the same location set but require distinct typed manifests. In the
real LLVM and Forge negative controls, shifts of 127 returned; 128
died with SIGILL at the actual localized precondition. Globalizing
only that private symbol in the Forge test copy preserves the
checked precondition bytes. There are no linked panic providers.

An unapproved root and a byte-identical alternate source path were
refused before emission. The prior isolated quad-to-double object
remains byte-identical. No default, wider cast path, full archive,
sysroot, or guest is being promoted here.
