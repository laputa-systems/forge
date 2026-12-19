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

## Host state and what is untimed

The host was busy through the untimed work: 1-minute load averages observed between
4.1 and 32.5 (the coordinator reported a 16-job Laputa world build and VM proofs).
At the final check (22:32 UTC) the marker
`/home/josh/repos/laputa-systems/laputa/.work/wt/vm-adopt/.work/tmp/world.done` was
absent and the 1-minute load was 6.87 (qemu-system-x86, buildkitd, claude). Per the
coordinator's instruction, **no cycle measurements are reported**. The cycle table is
pending below with the exact commands to fill it. Compile-cost wall times were also
taken under that load and are not reported; only load-independent instruction counts
are used here.

Available evidence is untimed: compilation tests, differential and guard-page tests,
SMT checks, static text/instruction shape, compile instruction counts, and two fresh
byte-identical rebuilds.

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
wall times are pending with the timing table below.

## Pending timing table

Not measured: valid cycle ratios for `kernels` and `kernels-v3` with the three backends,
and valid compile-cost wall/phase times. The host did not satisfy the coordinator's
condition (`world.done` exists and 1-minute load < 4). Do not fill these in from the
loaded run. Exact commands on an idle host:

```sh
h=research/meta-isa/harness.sh
export BACKENDS="llvm base forge"
export KROOT=.work/r1/k PROOT=.work/r1/p CROOT=.work/r1/c XROOT=.work/r1/x
export PLUGIN=.work/r1/plugin/release/librustc_codegen_forge.so
export BASE_PLUGIN=.work/plugin/release/librustc_codegen_forge.so
export CONSUMER_PLUGIN=.work/r1/plugin-1109/release/librustc_codegen_forge.so
export BASE_CONSUMER_PLUGIN=.work/plugin-1109/release/librustc_codegen_forge.so
export JOBS=8 CORE=6
$h run kernels 15    > .work/r1/runs-kernels.tsv
$h run kernels-v3 15 > .work/r1/runs-kernels-v3.tsv
$h summarize-arms .work/r1/runs-kernels.tsv    > .work/r1/summary-kernels.tsv
$h summarize-arms .work/r1/runs-kernels-v3.tsv > .work/r1/summary-kernels-v3.tsv
# For valid compile-cost times, rerun the same harness command on an idle host:
$h compile-cost > .work/r1/compile-cost.tsv
```

`summarize-arms` prints, for every pair (`llvm/base`, `llvm/forge`, `base/forge`),
median instructions/cycles and the median paired cycle ratio with a bootstrap 95% CI.
The table to fill in at the end of `r1-slice.md`:

| Suite | Kernel | LLVM/Forge cycles, CI | R1/R0 Forge cycles, CI | LLVM/R0 Forge cycles |
|---|---|---:|---:|---:|
| kernels | checksum, checksum_unrolled, add256, add256_wide, short_copy, and all others | pending | pending | pending |
| kernels-v3 | same | pending | pending | pending |

## Failures and limits

- The checksum and copy changes were not allowed to run at valid timing conditions, so
  this slice proves mechanism and static effect, not a cycle win. No speedup is claimed.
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
bounded (+0.37% worst case) and compile instruction cost is flat. The remaining
question — the magnitude of cycle-gap closure — is pending valid paired measurements
on an idle host; if those confirm the expected mechanism, this is ordinary compiler
work, not justification for a new IR operation.
