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

## Read-only typed admission checkpoint

Run the pinned compiler capture through the matching locally built Forge
backend, without fallback or staging:

```sh
bash tests/asterinas-binary128-narrow/typed-inventory.sh \
  "$EXACT_OSDK_CAPTURE" "$FRESH_ABSOLUTE_OUTPUT" "$FORGE_BACKEND"
# Repeat in a fresh directory with a fourth argument: --source-negative
```

This checks the exact captured argv hash, rustc revision, canonical source,
target and static/panic/LTO/cache conditions. The real C wrapper admits
one explicit direct binary128 input (16 bytes, alignment 16), direct
binary64 return (8 bytes, alignment 8), no unwind or variadics. Each body
uses DefPathHash, Instance kind, normalized substitutions, and concrete
FnAbi. The original root's first call reaches the typed C wrapper, then
the Rust `trunc::<f128,f64>` monomorph. Data records distinguish concrete
scalar bits, CTFE memory and compiler-provided caller locations.

Two fresh replays matched these byte-for-byte receipts:

| File | Contents | SHA-256 |
| --- | --- | --- |
| `items.tsv` | 43 typed bodies | `3a664cf318602cc348bd3a04a695ba98f6db9099ea7eea48cecbdbe5d602f458` |
| `graph.tsv` | 43 ABI records, 79 ordinary edges, one upstream boundary | `98e40de98d2e517074995b920ca5c8a3db1ea6adfbfc7de3185ee9980293e33d` |
| `data.tsv` | 107 records: 71 scalar, 35 caller-location, one CTFE slice | `8bff176e2134b6c9c36cfe5d367c6ac5eb012eaaa1178d10e6ae7bf07c024cb9` |

Thirty-two caller-location sites are in the concrete narrowing body.
This is not a one-to-one map to LLVM's 31 concrete-body data relocations.
The local `u128::unchecked_shr::precondition_check` block 3 calls
`panic_nounwind_fmt`: the pinned core metadata does not export its
optimized MIR, and an unguarded first traversal hit a rustc ICE at that
exact query. The guarded inventory uses rustc's own compiler-builtins
upstream-monomorphization predicate, the same one Forge call lowering
checks. This produces the one `X` row without querying its body. A
non-policy missing-MIR edge would instead be tagged `B`; none was
present. The panic FnAbi is a direct Rust call taking a 16-byte pair
`fmt::Arguments`, direct bool, and a non-null aligned caller-location
argument, returning never. Its parent reads one 185-byte immutable
format-diagnostic slice and passes an existing caller location.

Independently, the native LLVM fixture still links the actual localized
precondition from CGU .06. Shift 127 returned, shift 128 died with
SIGILL, and its failure arm materializes that format string before
`ud2`, with no linked `panic_nounwind_fmt` provider. The separate
`--source-negative` replay passed byte-identical inputs through a
relocated source path and failed the canonical-source guard before any
receipt rows. Neither typed run created an object or archive.

The X classification and independent LLVM branch are evidence for
how to check Forge next, not proof of its emitted call/trap/data
semantics. Keep this read-only until ordinary typed lowering, reachable
terminal behavior and every retained caller-data reference have been
audited and an isolated object passes the native oracle without LLVM.
The following isolated checkpoint does that for this root only.

## Isolated native Forge checkpoint

```sh
bash tests/asterinas-binary128-narrow/typed-inventory.sh \
  "$EXACT_OSDK_CAPTURE" "$FRESH_ABSOLUTE_OUTPUT" "$FORGE_BACKEND" --native
CANDIDATE="$FRESH_ABSOLUTE_OUTPUT/forge-quad-narrow-probe.o"
python3 tests/asterinas-binary128-narrow/audit-data.py "$EXACT_OSDK_LLVM_RLIB" "$CANDIDATE"
sh tests/asterinas-binary128-narrow/forge-candidate.sh \
  "$CANDIDATE" "$PINNED_NOV9_RUST_LLD" "$SECOND_FRESH_OUTPUT"
```

The optional native arm compares complete typed graph and data digests
before lowering. Its post-lowering data guard admits exactly two pinned
source paths, the immutable 185-byte precondition diagnostic, and the
reviewed 33 caller-location structures. All are local read-only data;
every location carries exactly one relocation to its correct path.
Forge preserves one second copy of trunc.rs:23:22; LLVM merges it and
pools source strings. An independent native relocation walk from the
public symbol reaches 68 LLVM sections, including 35 data sections,
and 69 Forge sections, including 36 data sections. The reachable
location payload and message match after accounting for that duplicate.
A copied Forge object with one location column flipped fails the
relocation audit.

Two independent captured invocations emitted byte-identical Forge
objects, SHA-256
`6cefb1b2b7f44d753b585d2d18d946a4b09a19572af5e7745595ee2e02fc8ebc`.
Using only that isolated object and the freestanding harness, both
native links passed all 299,632 bit-exact tests with executable SHA-256
`43f92fea47e65b8b415ffe9f92a497a1264398af6e85b8ba50bce654295fa1a6`.
The provider exports only `__trunctfdf2`, has no undefined symbols or
vector-register instructions, and is the sole definition observed
during link. Removing it fails before producing an ELF.

The exact Forge local shift-precondition code was also reachable using
a diagnostic copy where only that symbol was made global; its native
instruction bytes are checked unchanged. Shift 127 returned; shift
128 hit SIGILL with the real Forge `ud2` and no panic provider. The
source-bound refusal and no-output inventory still behave the same.
This is one exact reducing conversion with a standalone trap check,
not evidence for other widths/operators, a full compiler-builtins
archive, a Forge sysroot, or a guest. Neither default nor KVM changed.
