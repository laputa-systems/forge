# Pinned x86-64 OSDK `FpResult<f128>` ABI witness

This is an independent LLVM reference for the original
`libm_math::generic::fma::fma_round::<f128>` and
`libm_math::generic::sqrt::sqrt_round::<f128>` monomorphs in the exact
Nov 9 Asterinas OSDK `compiler_builtins` build. It uses neither a
user-defined substitute aggregate nor a C-ABI return approximation.
The runner pins the whole archive and linker, extracts exact CGU .02 and
.07, checks DWARF and relocations, links their original symbols and
asserts which members supplied them. No Forge lowering is implemented.

```sh
sh tests/asterinas-binary128-fp-result/run.sh \
  "$OSDK_LLVM_COMPILER_BUILTINS_RLIB" "$NOV9_RUST_LLD" "$NEW_ABSOLUTE_OUTPUT_PATH"
```

Rustc revision: `5b7b37aefcb5b2fba3c2392bc9065b9e4602d494`; target:
`x86_64-unknown-none` with the OSDK no-red-zone and soft-float
configuration. The reference is the rebuilt archive (not the stock
distributed November 9 rlib). Linux native x86-64 is required to
execute the freestanding witness. On our Debian host an Alpine musl
loader adapter exec'd the same SHA-verified rust-lld supplied as
`NOV9_RUST_LLD`; a musl host should run the linker directly.

## Proven layout and call shape

Both exact members' DWARF gives size 32, alignment 16, with `val`
(binary128, alignment 16) at offset 0 and `Status` (one byte, alignment
1) at offset 16. Bytes 17–31 are not part of the contract. The caller
uses a real 16-aligned destination with guards on either side and
fresh stack slots. It checks low and high result limbs for normal FMA
and square root, distinguishes invalid square root status from a
finite result, and avoids prescribing a NaN payload.

| Root | Native ABI at function entry |
| --- | --- |
| `fma_round::<f128>` | Hidden return destination RDI; x low/high RSI/RDX; y RCX/R8; z R9/[RSP+8]; Round byte [RSP+16]. |
| `sqrt_round::<f128>` | Hidden return destination RDI; x low/high RSI/RDX; Round CL. |

The Round locations come from the original code: FMA loads offsets
`0x4e0` and `0x4e8` after subtracting `0x4d8` from RSP; sqrt copies
ECX at entry and uses its low byte. This is not a rounding behavior
qualification. All four sqrt(2) modes returned the same value in an
exploratory run, so the checked numerical witness uses nearest only.

Two isolated runs matched ELF SHA-256
`016028addf58d7c588723a579b3101f39c0deddaaac5ddd184e7c3f37bf0221a`.
The real roots passed (exit 0); moving the split FMA high limb into
the wrong stack slot exited 24; reading the invalid result's status at
the wrong offset exited 26. A misaligned destination is refused by the
witness before calling Rust (21), not deliberately passed into a Rust ABI
whose alignment contract that would violate. Cross-boundary guard bytes
are checked; internal padding bytes are never compared.

The exact root sections use GPRs and no vector registers.
FMA reports 33 direct `R_X86_64_32S` read-only data references and
94 `R_X86_64_PLT32` sites; sqrt reports 31 and 69 respectively.
Those counts classify the root relocation records only. They neither
complete the transitive helper/data closure audit nor certify that
an equivalent Forge archive, mixed sysroot, or guest can link or run.
