# MetaISA R1 slice: ordinary compiler arms and G1

Measured 2026-12-19 on the R0 host (AMD Ryzen 9 9950X, Zen 5). Inputs are the pinned
R0 inputs and workloads in [research/meta-isa](../../../research/meta-isa), with the
R1 kernel and harness changes in this checkout. The branch is `lane/meta-isa-r1` at
`16535e6e` (R0 wip carry commit) plus:

- `10bb4b42` `perf(x86): lower multiword carries through adc and sbb` (v3 and spill
  tests for the carry arm)
- `ac22ff20` `perf(opt): inline copies up to 32 bytes with overlapping 16-byte moves`
- `4db90294` `perf(opt): unroll countdown loops whose guard matches their step`

The pushed wip commit was kept; no pushed commit was amended. The R0 plugins and
builds remain at `.work/plugin`, `.work/plugin-1109`, `.work/tool`, `.work/k`, `.work/x`.

## Host state

The static, solver, test and instruction-count results were taken while the host ran other work;
they do not depend on load. The kernel cycles were taken later with nothing else started on the
host: `perf-gate-ready` returned 0 before the runs but 75 (busy) after each suite, so treat them as
**busy host: paired ratio**. Backend order alternates within every pair, and only differences
outside the confidence interval and above 10% are claimed. Compile-cost wall times were not retaken.

## What was tried

### 1. Carry arm (`10bb4b42` on top of the pushed wip `16535e6e`)

The pushed commit added multiword carry lowering through `adc`/`sbb`, with carry
reloads when flags are lost. This commit adds:

- x86-64-v3 coverage via an exported `target_features` marker (`avx,avx2,bmi1,bmi2,
  f16c,fma,lzcnt,movbe,xsave`) alongside baseline x86-64.
- Explicit spill-between-limbs tests (`spills_between_limbs_keep_the_carry_in_the_flags`
  and `spills_between_limbs_do_not_change_the_result`): stores/loads and 12 live
  `imul` values between limbs still give `(alu add=3, setb=1, reloads=0)` and the
  expected 4-limb result.
- A second 1,000-program random differential run on x86-64-v3 (the baseline run is
  2,000 programs), both against an independent u128 model.

No byte-pinned, `i128`, or other existing expectations moved. The carry is proven to
be a 0/1 flag by the tests and the SMT model; no `adc reg,[mem]` was introduced and
no `LowerCtx` fields were added.

### 2. Copy arm (`ac22ff20`)

`small_copy` inlined copies up to 16 bytes with overlapping end loads. Raise
`INLINE_MAX` to 32 and add a 16-byte tier:

```text
n > 32: memcpy
n >= 16: load.v128 src+0; load.v128 src+n-16; store dst+0; store dst+n-16
n >= 8:  two overlapping 8-byte moves
n >= 4:  two overlapping 4-byte moves
n >= 1:  bytes 0, n/2, n-1
n == 0:  nothing
```

Both 16-byte loads precede both stores, so overlapping copies are still safe. The
interpreter test now runs lengths 0..=33 at allocation boundaries and overlap offsets
one and two.

A native guard-page test in [research/meta-isa/guard_copy.rs](../../../research/meta-isa/guard_copy.rs)
covers both end and start guard pages for source/destination, and overlapping copies
with positive/negative displacements including lengths 0..=33:

```text
$ rustc +nightly-2026-11-13 --edition=2024 --target x86_64-unknown-linux-musl \
    -Copt-level=3 -Cpanic=abort -Cdebuginfo=0 \
    -Zcodegen-backend=$PWD/.work/r1/plugin/release/librustc_codegen_forge.so \
    research/meta-isa/guard_copy.rs -o .work/r1/guard_copy
$ ./.work/r1/guard_copy
guard_copy: 727 cases passed
```

Disassembly of `guard_copy`/`guard_move` shows `cmp $0x20`, two overlapping `movups`
loads before the two stores, and the 8/4/byte tiers; `n > 32` calls `memcpy`/`memmove`.

### 3. Unrolling the countdown checksum loop (`4db90294`)

The checksum loop's optimized IR is top-tested with `icmp ule 8, rem` and
`rem' = rem - 8`. `runroll` only accepted `p != end` / `p == end` on a back-edge value.
The extension recognizes a header parameter test equivalent to `p >= k` with a
constant `k` (including the strict/weak exit-order forms) when the back edge subtracts
exactly `k`, and guards the four unrolled iterations with `p >= 4k`; the remainder
stays in the original loop, including non-multiple trip counts. The unit test
`countdown_loops_unroll_when_the_guard_matches_the_step` checks interpretation for
0..=41 trips and rejects an off-by-one guard.

With the carry matcher, Forge now lowers the original `checksum` loop (both x86-64 and
x86-64-v3) to a 4-word block: one `add` plus three `adc` word instructions and the
materialising `adc $0`, with four loads (Forge still does not fold a load into the
first `add`). For example, in the new x86-64 kernel binary:

```text
mov (%rdi),%rcx ; add %rcx,%rax
mov 0x8(%rdi),%rcx ; adc %rcx,%rax
mov 0x10(%rdi),%rcx ; adc %rcx,%rax
mov 0x18(%rdi),%rcx ; adc %rcx,%rax
adc $0x0,%rax
```

The added `checksum_unrolled` kernel (a hand-unrolled 4-word Rust body) confirms the
same end-around chain; `runroll` also unrolls its 32-byte loop fourfold to 16 words,
showing the two ordinary arms compose. At 50 rounds on both CPUs, `checksum`,
`checksum_unrolled` and `checksum_hand` all print `0000000000a5abb8` for LLVM, R0
Forge and R1 Forge.

### 4. SMT models and negative controls

Files: [research/meta-isa/smt/](../../../research/meta-isa/smt) and runner
[research/meta-isa/z3-check.sh](../../../research/meta-isa/z3-check.sh). Solver:
`.work/z3/root/usr/bin/z3` (Z3 5.4.1) with
`LD_LIBRARY_PATH=.work/z3/root/usr/lib`.

Run:

```sh
$ sh research/meta-isa/z3-check.sh
carry_limb.smt2: unsat
carry_limb_wrong.smt2: sat
copy_extent.smt2: unsat
copy_extent_wrong.smt2: sat
end_around.smt2: unsat
end_around_wrong.smt2: sat
```

- `carry_limb.smt2`: for four arbitrary 64-bit words and accumulator, the `add`/`adc`
  chain plus final `adc 0` equals four applications of the two-operand overflow
  recurrence; every extracted carry widens to 0 or 1, and the final materialisation
  does not wrap. `_wrong` materialises a set CF as 2 and is sat.
- `end_around.smt2`: for two-operand `s + w`, `low + carry` never wraps, and fusing
  that carry into the next word as `adc low, next` equals `overflowing_add(low+carry,
  next)`. `_wrong` uses the off-by-one carry condition `s+w >= 2^64-1`; it wraps and
  is sat.
- `copy_extent.smt2`: for `n` in 0..=32, every destination byte in `[0,n)` gets the
  original source byte, no byte outside `[0,n)` is written, and because all reads come
  from the pre-store memory this holds for every overlap displacement. `_wrong`
  raises the threshold to 33 with 16-byte end chunks, leaving a gap byte 16 and is sat.

These are bounded pure-bitvector / byte-array models of the transformations, not
models of ELF encoding, EFLAGS liveness, traps, or concurrency.

## Verification and static results

### Regression suites

Command:

```sh
$ nice -n 10 cargo test --locked -j6 --target-dir .work/test \
    -p forge-ir -p forge-interp -p forge-opt -p forge-x86_64 -p forge-codegen -p forge
```

All 66 test binaries passed: 2,023 passed, 0 failed, 5 ignored. Key results:
`carry_chain` 9 passed; `forge-codegen` 127 passed; `forge-opt` 1,156 passed;
`forge-x86_64` unit tests 147 passed (plus all integration tests); `forge` includes
`e2e_i128`, `e2e_basic`, `e2e_stress`, `e2e_torture`, `e2e_unwind` and all other
suites. No existing expectation was changed.

### Two fresh byte-identical builds

```sh
$ env BACKENDS="forge" KROOT=".work/r1/k" PROOT=".work/r1/p" CROOT=".work/r1/c" \
    PLUGIN=".work/r1/plugin/release/librustc_codegen_forge.so" JOBS=8 \
    nice -n 10 research/meta-isa/harness.sh build > .work/r1/logs/harness-build.log
```

All 18 artifacts (`kernels-x86-64`, `kernels-x86-64-v3`, 14 `bench/programs`, `realworld`,
`synbench`) were byte-identical between pass 1 and pass 2. Table:
[research/meta-isa/data/r1/hashes.tsv](../../../research/meta-isa/data/r1/hashes.tsv).

### Text and shape

`shape` was run with `BACKENDS="llvm base forge"` where `base` is the R0 plugin and
`forge` is the R1 plugin; full table in
[research/meta-isa/data/r1/shape.tsv](../../../research/meta-isa/data/r1/shape.tsv).
The R0 LLVM/R0-Forge rows for XSH and fixtures come from the existing R0 builds;
the kernel rows were all rebuilt from the current kernel source with the same
harness. Text bytes:

| Fixture | LLVM | R0 Forge (`base`) | R1 Forge (`forge`) | R1 vs R0 | R1 vs LLVM |
|---|---:|---:|---:|---:|---:|
| `xsh` | 28,290,313 | 29,736,319 | 29,843,519 | +107,200 (+0.36%) | +1,553,206 (+5.49%) |
| `xsht` | 41,645,913 | 34,272,591 | 34,398,479 | +125,888 (+0.37%) | -7,247,434 (-17.40%) |
| `kernels-x86-64` | 345,420 | 376,419 | 376,995 | +576 (+0.15%) | +31,575 (+9.14%) |
| `kernels-x86-64-v3` | 330,460 | 358,771 | 359,795 | +1,024 (+0.29%) | +29,335 (+8.88%) |
| `realworld` | 1,077,692 | 1,146,307 | 1,148,611 | +2,304 (+0.20%) | +70,919 (+6.58%) |
| `synbench` | 950,197 | 974,211 | 974,595 | +384 (+0.04%) | +24,398 (+2.57%) |

Every fixture is within +0.37% of R0 Forge; no fixture exceeds the plan's 3% text
growth budget. The kernel binary includes the new `checksum_unrolled` benchmark
(+512 bytes x86-64 / +576 bytes x86-64-v3 versus the old R0 kernel row in
`data/shape.tsv`); the base→forge delta above is compiler-only on identical source.
XSH static instructions rise 0.37%
(from 6,932,920 to 6,958,740) and stack stores stay flat (+0.04%); Forge remains
about 9.4% above LLVM in XSH instructions and 25.8% above in static stack loads.

### Compile cost (load-independent instruction counts)

`compile-cost` was run with `BACKENDS="llvm base forge"`; raw output is in
`.work/r1/compile-cost-raw.tsv`. Only the `instructions` column is reported here; its
`task_ms` and phase columns are not valid under the current load. Extracted table:
[research/meta-isa/data/r1/compile-cost-instructions.tsv](../../../research/meta-isa/data/r1/compile-cost-instructions.tsv).

Across 14 programs, R1 Forge / R0 Forge instruction counts range from
`0.999633` to `1.000174` (max change +0.017%); R1/R0 ≈ 1.000 for every program. The
R1/LLVM instruction ratios remain 0.318..0.811, matching the R0 picture. Compile-cost
wall times were not retaken on an idle host.

## Kernel cycles

Median paired cycle ratios of 15 interleaved pairs with bootstrap 95% intervals; below 1 the first
named build is faster. Busy host: paired ratio.

### x86-64

| Kernel | R1/R0 Forge | R1 Forge/LLVM | R0 Forge/LLVM |
|---|---:|---:|---:|
| add256 | 0.502 [0.501, 0.504] | 1.165 [1.151, 1.185] | 2.320 [2.299, 2.339] |
| add256_wide | 0.999 [0.995, 1.000] | 1.289 [1.278, 1.292] | 1.291 [1.282, 1.295] |
| add256_hand | 1.000 [0.998, 1.001] | 0.936 [0.934, 0.941] | 0.936 [0.932, 0.940] |
| mul256 | 0.999 [0.998, 1.000] | 1.047 [1.045, 1.049] | 1.048 [1.046, 1.050] |
| mul256_hand | 1.000 [0.999, 1.000] | 1.050 [1.049, 1.051] | 1.050 [1.049, 1.051] |
| field51 | 0.999 [0.980, 1.021] | 1.000 [0.979, 1.017] | 1.000 [0.982, 1.000] |
| checksum | 0.266 [0.265, 0.266] | 0.585 [0.585, 0.588] | 2.205 [2.204, 2.207] |
| checksum_hand | 0.979 [0.977, 0.981] | 1.013 [1.010, 1.015] | 1.034 [1.034, 1.035] |
| escape_scan_32 | 0.922 [0.772, 1.436] | 0.951 [0.917, 1.251] | 1.055 [0.909, 1.218] |
| escape_scan_32_hand | 1.000 [1.000, 1.002] | 1.105 [1.038, 1.106] | 1.105 [1.081, 1.106] |
| escape_scan_1k | 1.001 [0.911, 1.217] | 1.091 [0.911, 1.131] | 1.007 [0.940, 1.121] |
| escape_scan_1k_hand | 1.001 [0.997, 1.006] | 0.763 [0.762, 0.766] | 0.763 [0.760, 0.765] |
| delimiter_scan_1k | 1.000 [1.000, 1.008] | 1.006 [1.004, 1.018] | 1.005 [1.004, 1.007] |
| delimiter_scan_1k_hand | 1.020 [1.017, 1.044] | 1.198 [1.195, 1.227] | 1.174 [1.172, 1.184] |
| newline_count | 1.000 [0.999, 1.000] | 0.750 [0.750, 0.751] | 0.750 [0.750, 0.751] |
| decimal_parse | 1.001 [0.999, 1.003] | 1.091 [1.088, 1.095] | 1.089 [1.087, 1.092] |
| varint_decode | 0.996 [0.989, 1.004] | 1.038 [1.034, 1.041] | 1.045 [1.035, 1.047] |
| bitfield_repack | 1.001 [1.000, 1.002] | 1.361 [1.359, 1.362] | 1.360 [1.359, 1.361] |
| first_zero | 1.000 [0.990, 1.030] | 1.018 [1.009, 1.079] | 1.018 [1.011, 1.052] |
| id_alloc | 1.001 [1.000, 1.002] | 0.963 [0.962, 0.965] | 0.963 [0.961, 0.965] |
| id_range | 1.001 [0.999, 1.004] | 1.040 [1.037, 1.042] | 1.041 [1.036, 1.043] |
| record_copy | 0.980 [0.967, 1.000] | 1.078 [1.078, 1.079] | 1.100 [1.078, 1.116] |
| short_copy | 0.160 [0.158, 0.161] | 0.063 [0.063, 0.064] | 0.394 [0.390, 0.405] |
| short_copy_hand | 1.007 [0.991, 1.016] | 1.046 [1.034, 1.080] | 1.037 [1.024, 1.070] |
| checked_gather | 0.994 [0.984, 1.000] | 1.102 [1.029, 1.127] | 1.125 [1.040, 1.145] |
| boxed_churn | 1.008 [0.998, 1.014] | 1.007 [0.988, 1.024] | 0.999 [0.989, 1.011] |
| chacha20 | 1.000 [1.000, 1.000] | 0.934 [0.934, 0.934] | 0.934 [0.934, 0.934] |
| sha512 | 0.996 [0.993, 0.997] | 1.003 [1.002, 1.005] | 1.008 [1.006, 1.009] |
| siphash | 1.001 [1.001, 1.002] | 1.000 [1.000, 1.001] | 0.999 [0.999, 0.999] |
| checksum_unrolled | 0.377 [0.376, 0.381] | 0.489 [0.489, 0.494] | 1.298 [1.298, 1.299] |

### x86-64-v3

| Kernel | R1/R0 Forge | R1 Forge/LLVM | R0 Forge/LLVM |
|---|---:|---:|---:|
| add256 | 0.492 [0.491, 0.495] | 1.212 [1.207, 1.215] | 2.461 [2.448, 2.464] |
| add256_wide | 1.001 [0.999, 1.003] | 0.777 [0.776, 0.779] | 0.776 [0.776, 0.780] |
| add256_hand | 0.992 [0.990, 0.993] | 1.160 [1.151, 1.166] | 1.171 [1.164, 1.177] |
| mul256 | 0.999 [0.998, 1.000] | 1.043 [1.041, 1.044] | 1.044 [1.042, 1.045] |
| mul256_hand | 1.000 [0.999, 1.001] | 0.988 [0.986, 1.000] | 0.987 [0.984, 0.991] |
| field51 | 1.000 [0.979, 1.004] | 0.963 [0.962, 0.984] | 0.976 [0.962, 0.984] |
| checksum | 0.264 [0.264, 0.264] | 0.584 [0.583, 0.584] | 2.211 [2.209, 2.213] |
| checksum_hand | 0.984 [0.983, 0.984] | 1.019 [1.018, 1.019] | 1.036 [1.036, 1.037] |
| escape_scan_32 | 1.089 [1.045, 1.125] | 1.119 [1.011, 1.227] | 1.013 [0.939, 1.048] |
| escape_scan_32_hand | 0.996 [0.978, 1.000] | 0.999 [0.993, 1.001] | 1.001 [0.999, 1.020] |
| escape_scan_1k | 0.959 [0.779, 0.989] | 0.834 [0.815, 0.869] | 0.848 [0.826, 1.098] |
| escape_scan_1k_hand | 1.000 [0.995, 1.000] | 0.993 [0.991, 0.997] | 0.994 [0.991, 0.996] |
| delimiter_scan_1k | 1.001 [1.000, 1.002] | 1.005 [1.004, 1.009] | 1.003 [1.002, 1.009] |
| delimiter_scan_1k_hand | 0.986 [0.970, 1.001] | 0.953 [0.951, 0.960] | 0.968 [0.949, 0.980] |
| newline_count | 1.000 [1.000, 1.001] | 1.254 [1.252, 1.256] | 1.254 [1.250, 1.258] |
| decimal_parse | 1.000 [0.997, 1.006] | 0.927 [0.831, 1.009] | 0.918 [0.824, 1.007] |
| varint_decode | 0.992 [0.975, 1.008] | 1.111 [1.098, 1.116] | 1.120 [1.100, 1.138] |
| bitfield_repack | 0.997 [0.993, 1.001] | 1.486 [1.483, 1.494] | 1.495 [1.492, 1.497] |
| first_zero | 1.003 [0.994, 1.006] | 0.584 [0.558, 0.635] | 0.583 [0.567, 0.632] |
| id_alloc | 0.961 [0.959, 0.964] | 0.965 [0.963, 0.966] | 1.005 [1.004, 1.006] |
| id_range | 0.999 [0.997, 1.002] | 1.081 [1.078, 1.081] | 1.081 [1.079, 1.085] |
| record_copy | 1.000 [1.000, 1.000] | 0.934 [0.930, 0.937] | 0.934 [0.931, 0.936] |
| short_copy | 0.163 [0.163, 0.165] | 0.066 [0.063, 0.067] | 0.400 [0.382, 0.412] |
| short_copy_hand | 0.994 [0.977, 1.020] | 1.148 [1.104, 1.154] | 1.132 [1.124, 1.168] |
| checked_gather | 0.999 [0.995, 1.013] | 1.159 [1.134, 1.180] | 1.162 [1.133, 1.167] |
| boxed_churn | 1.003 [0.990, 1.008] | 0.999 [0.991, 1.012] | 1.001 [0.991, 1.006] |
| chacha20 | 1.001 [0.988, 1.004] | 1.142 [1.140, 1.144] | 1.142 [1.138, 1.144] |
| sha512 | 1.000 [1.000, 1.001] | 1.043 [1.042, 1.045] | 1.043 [1.042, 1.044] |
| siphash | 1.000 [1.000, 1.000] | 0.999 [0.999, 0.999] | 0.999 [0.999, 0.999] |
| checksum_unrolled | 0.378 [0.378, 0.379] | 0.489 [0.488, 0.489] | 1.292 [1.289, 1.293] |

Four kernels move, all by the intended mechanism: `add256` (carry lowering), `checksum` and
`checksum_unrolled` (carry lowering on the unrolled loop) and `short_copy` (inline copies of 17 to
32 bytes). The v3 `escape_scan_32` ratio of 1.089 executes the same instructions in both builds, so
it is layout or noise and is undecided. `add256` still costs 1.17 to 1.21 times LLVM's cycles.

```sh
export BACKENDS="llvm base forge" KROOT=.work/r1/k CORE=6
export PLUGIN=.work/r1/plugin/release/librustc_codegen_forge.so
export BASE_PLUGIN=.work/plugin/release/librustc_codegen_forge.so
research/meta-isa/harness.sh run kernels 15 > runs.tsv
research/meta-isa/harness.sh summarize-arms runs.tsv
```

## Effect on XSH

Retired instructions of the seven development workloads, three pairs. R1/R0 Forge is 1.000 or 1.001
on every one, so none of these arms helps XSH.

| Workload | R0 Forge/LLVM | R1 Forge/LLVM |
|---|---:|---:|
| json_lines_batch | 1.237 | 1.238 |
| fmt_batch | 1.324 | 1.324 |
| quote_batch | 1.210 | 1.211 |
| cli_repeated_parse | 1.203 | 1.205 |
| text_pad_batch | 1.325 | 1.324 |
| checksum_batch | 1.269 | 1.269 |
| mime_batch | 1.287 | 1.288 |

## Failures and limits

- The wins are confined to kernels. No measured XSH workload contains a hot loop these arms change.
- Forge still emits a separate load before the first `add` in each 4-word checksum
  block; `adc reg,[mem]` remains intentionally out of scope. `runroll` uses a fixed
  factor of 4 (LLVM's unroll choice in R0 was 8); both are ordinary follow-ups, not
  reasons for a new IR operation.
- `runroll`'s countdown recognition is general; it also unrolled other matching loops
  in this build (for example the explicit 32-byte `checksum_unrolled` loop to 16
  words). Text growth stayed within +0.37% on all measured fixtures, but held-out
  code-size effects are not exhausted.
- XSH was rebuilt once with the new consumer plugin; the byte-identical check covers
  the harness build set (kernels, `bench/programs`, `realworld`, `synbench`), not a
  second XSH build.
- The SMT models bound the arithmetic/copy transformations; they do not prove the
  emitter's byte encoding or every flag-liveness path. The native guard-page test is
  x86-64 Linux only.
- R0's host/baseline caveats still apply: the host is Zen 5 rather than the plan's
  Zen 4, and no held-out fleet profile shows a hot carry/checksum loop.

## G1 recommendation

Keep the ordinary arms and **do not add a new IR operation or semantic layer for R1**
on this evidence. The carry matcher turns multiword `overflowing_add` chains into
`adc`/`sbb` (with proven 0/1 carries, v3 and spill coverage); extending `runroll` to
recognize the checksum's `rem >= 8` countdown removes the unrolling blocker that R0
identified, so the checksum loop reaches the same `add; adc...; adc 0` form as the
hand-written loop without new IR; and the 32-byte `small_copy` arm extends bounded copy
inlining with overlapping loads and page-end/overlap checks. Static text growth is
bounded (+0.37% worst case) and compile instruction cost is flat. The kernel cycles confirm the
mechanism: ordinary passes close the gaps R0 attributed to missing semantics, and `checksum` and
`short_copy` now beat LLVM. G1 therefore stays with the null hypothesis: the existing IR suffices
for this family. XSH's 20% to 33% instruction gap to LLVM is elsewhere, and is the better target.

## Implementation size

Compiler source is 293 lines of carry lowering plus 227 changed lines across `ops.rs`,
`runroll.rs` and `smallcopy.rs`, with 515 lines of carry tests. Verification adds six SMT files and
one native guard-page test. There is no new IR operation, so no other target or pass changes.
