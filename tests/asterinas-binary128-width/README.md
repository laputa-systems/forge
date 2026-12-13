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
