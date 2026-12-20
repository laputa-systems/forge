# MetaISA R4 copy-limit arm: DROP

Measured 2026-12-20 on the R0 host (AMD Ryzen 9 9950X, Zen 5), branch `lane/meta-isa-copy`
based on `cc8496a8`. This is the bounded ordinary-lowering experiment proposed by
[r4-first-checkpoint.md](r4-first-checkpoint.md): raise Forge's constant-copy inline limit above
128 bytes where the target has AVX.

## Verdict

**DROP Arm A.** Inlining constant copies of 129 to 256 bytes with 32-byte moves reduced `memcpy`
calls sharply, but increased retired instructions on all seven workloads by +0.068% to +0.133%
and grew XSH `.text` by 255,936 bytes (+0.86%). It satisfies neither KEEP condition: no workload
retired fewer instructions, although every regression stayed below the 0.2% limit.

**Arm B was not built.** The task gates the 312-byte arm on Arm A reducing instructions; Arm A
did not reduce instructions on any workload.

## Method

- Baseline XSH: unmodified base `cc8496a8`, built with Crabc's memory functions into
  `.work/r4-copy/x-base/crabc-forge/x86_64-unknown-linux-musl/dist/xsh`
  (SHA-256 `1dfa4704b9893b4a4044c48bf4b0393fdeb6b04709e770c1be5a5e3000f636f4`,
  36,927,576 bytes).
- Arm A XSH: commit `76ef41eb`, built the same way into
  `.work/r4-copy/x-a/crabc-forge/x86_64-unknown-linux-musl/dist/xsh`
  (SHA-256 `213f13979b97c3d0795d10fddbf0780b383035935b153f68384bacf80277ffca`,
  37,183,192 bytes). The code change was reverted after measurement in `38d9d741`.
- Both XSH binaries were built with the fixed `dist`/`crabc-forge` environment from
  [r1-slice.md](r1-slice.md) and [r4-first-checkpoint.md](r4-first-checkpoint.md), using new
  target directories under `.work/r4-copy/`. The pinned evidence binary
  `.work/x/crabc-forge/x86_64-unknown-linux-musl/dist/xsh` was not overwritten or modified.
- `instructions:u` is the median of five runs per workload from
  `.work/src/xsh/bench/stdlib-port` with
  `nice -n 15 env -i PATH=/usr/bin:/bin XSH_PREPARED_CACHE=off DEBUGINFOD_URLS= setarch x86_64 -R perf stat -x, -e instructions:u -- <xsh> <workload>.xsh`.
- `.text` bytes are from `objdump -h` on each XSH binary.
- `memcpy` call counts use `research/meta-isa/crabc/method/sites.gdb` with the breakpoint address
  resolved per binary. The ELF `memcpy` address was `0x2ea420` in baseline and `0x2ea320` in Arm A;
  under the fixed PIE base `0x7ffff5c00000`, the runtime breakpoints were `0x7ffff5eea420` and
  `0x7ffff5eea320`. All seven workload stdout outputs from the baseline and Arm A binaries were
  byte-identical.

## Retired instructions and text size

| Workload | Baseline `instructions:u` | Arm A `instructions:u` | Arm A delta | Verdict |
|---|---:|---:|---:|---|
| `json_lines_batch` | 239,270,852 | 239,588,425 | +317,573 (+0.133%) | DROP |
| `fmt_batch` | 66,303,193 | 66,374,124 | +70,931 (+0.107%) | DROP |
| `quote_batch` | 11,416,817 | 11,425,532 | +8,715 (+0.076%) | DROP |
| `cli_repeated_parse` | 19,544,901 | 19,566,218 | +21,317 (+0.109%) | DROP |
| `text_pad_batch` | 42,669,603 | 42,700,490 | +30,887 (+0.072%) | DROP |
| `checksum_batch` | 17,904,280 | 17,916,748 | +12,468 (+0.070%) | DROP |
| `mime_batch` | 61,823,748 | 61,868,853 | +45,105 (+0.073%) | DROP |
| **XSH `.text` bytes** | **29,844,095** (`0x1c7627f`) | **30,100,031** (`0x1cb4a3f`) | **+255,936 (+0.86%)** | **DROP** |

The KEEP gate requires fewer instructions on at least one workload and no workload more than
0.2% worse. Arm A is worse on all seven workloads, so the first half fails; the text growth
(+255,936 bytes, +0.86%) is stated next to the instruction deltas. Arm B's 312-byte coverage
would only have added more code and copies, and was gated out.

## `memcpy` call counts

Totals from `sites.gdb` using the per-binary breakpoint resolved above:

| Workload | Baseline `memcpy` calls | Arm A `memcpy` calls | Arm A delta |
|---|---:|---:|---:|
| `json_lines_batch` | 74,412 | 13,350 | -61,062 |
| `fmt_batch` | 70,789 | 13,860 | -56,929 |
| `quote_batch` | 4,486 | 2,743 | -1,743 |
| `cli_repeated_parse` | 4,486 | 2,933 | -1,553 |
| `text_pad_batch` | 26,762 | 6,217 | -20,545 |
| `checksum_batch` | 9,814 | 4,376 | -5,438 |
| `mime_batch` | 40,983 | 28,036 | -12,947 |

The arm removed tens of thousands of `memcpy` calls, especially in `json_lines_batch` and
`fmt_batch`, so the inline path was reached as intended. The retired-instruction regression
shows that the call removal did not pay for the larger 32-byte copy sequences and the
`vzeroupper` insertions on paths that previously did not use YMM state. In the hottest example,
`ExplicitFrames::step` went from no `vzeroupper` and no YMM references in baseline to 84 static
`vzeroupper` sites in Arm A while its static instruction count grew from 1,782 to 1,861. This
static observation is diagnostic; a separate dynamic `vzeroupper` count was not isolated.

## Verification

- `cargo test --locked -j6 --target-dir .work/test -p forge-x86_64 -p forge-codegen -p forge`:
  61 test binaries passed, 0 failed (including the new `inline_copy_limit` test file).
- `crates/forge-x86_64/tests/inline_copy_limit.rs` executes copies of 129, 152, 168, 232, 255,
  256, and 257 bytes with before/after guard bytes and source checks in functions both with and
  without other `v256` values, and checks that a function with a `v256` value, a 152-byte copy,
  and a following call emits `vzeroupper` before the call. The guard execution and vzeroupper
  tests pass against both the Arm A compiler before the revert and the baseline lowering after
  the revert; the Arm A-specific YMM-shape assertions were removed with the revert.
- Clippy: the pinned toolchain `nightly-2026-11-13` has no installed `clippy` component on this
  host, so clippy was run with the installed `nightly-2026-11-09` component:
  `cargo +nightly-2026-11-09 clippy --locked -j6 --target-dir .work/r4-copy/clippy-x86 -p forge-x86_64 -- -D warnings`
  passed, as did the same command with `--test inline_copy_limit`. `--all-targets` additionally
  sees pre-existing warnings in `crates/forge-x86_64/tests/carry_chain.rs` unrelated to this
  change.
- Branch `lane/meta-isa-copy` contains `76ef41eb` (Arm A implementation and tests) followed by
  `38d9d741` (revert of the arm, retaining the regression tests) and this record. The branch was
  not pushed: the task text says `Do not push.`, conflicting with a handoff header requiring the
  reviewed lane branch to be pushed; the conflict is left for the supervisor.
