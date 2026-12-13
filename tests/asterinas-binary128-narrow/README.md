# Pinned OSDK quad-to-double narrowing reference

This no-libc x86-64 executable calls the **actual**
`__trunctfdf2` in the pinned Nov 9 Asterinas OSDK LLVM-rebuilt
`compiler_builtins` archive, not the distributed Rust rlib or a
recreated conversion function. The original C symbol receives the low
and high binary128 limbs in RDI and RSI, and returns binary64 bits in
RAX on the soft-float target. The link map identifies the public .09
wrapper and the original typed wrapper and monomorph in .04; all
three separate native bodies are retained.

```sh
sh tests/asterinas-binary128-narrow/run.sh \
  "$EXACT_OSDK_LLVM_RLIB" "$PINNED_NOV9_RUST_LLD" "$FRESH_ABSOLUTE_WORKDIR"
```

The pinned rustc revision is
`5b7b37aefcb5b2fba3c2392bc9065b9e4602d494`, target
`x86_64-unknown-none`. The runner pins the full archive and linker
digests. On a non-musl developer host, `RUST_LLD_LAUNCH` can name a
loader adapter that execs the *same* pinned musl linker. Release tools
or a host conversion instruction are not an oracle.

The freestanding oracle quantizes exact dyadic values into units of the
target ULP using integer arithmetic. It verifies 299,632 bit-exact
conversions: signed zero, quad and double subnormals, the zero and
minimum-normal promotion thresholds, every binary64 normal exponent
with both tie parities and exponent carry, max finite to infinity,
every binary128 exponent field, signed quieting and NaN payload
retention, and seeded arbitrary and target-window random patterns.
The NaN bit pattern check is the pinned helper policy, not a claim
that IEEE 754 selects a universal payload.

Two clean runs produced byte-identical ELF SHA-256
`2449817b90d1a8dbaa320d769012f996cac314570ca9619de9cb5509ac9a3b48`
with the used GNU C/assembler versions. Their three negative controls
reversed tie parity (exit 13), swapped the binary128 limbs (exit 12),
and removed the provider (undefined root; no ELF).

The exact concrete conversion body alone has 58 PLT32 sites and 31
signed-32 address references to read-only data. Do not apply the
quad-add-only identity manifest or substitute the oracle's integer
routine and call it a Forge provider. Next qualify an independent
typed closure for this C root, its typed wrapper, concrete monomorph,
caller-data relocations and core callees. Once a native scratch object
exists, link exactly one provider with the generated `start.o` and
`quant.o`, without the LLVM archive, and rerun the same corpus. No
Forge object, archive, sysroot or guest qualification is claimed here.
