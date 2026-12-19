# MetaISA R0: baseline and opportunity census

Measured 2026-12-19 on an AMD Ryzen 9 9950X (Zen 5). Zen 4, the plan's tier, was
unavailable, and no number here describes it. Inputs are pinned in
[inputs.toml](../../../research/meta-isa/inputs.toml) and workload families in
[families.toml](../../../research/meta-isa/families.toml), which was committed before any profile was read.

## Verdict

**The count gate passes; the architecture case does not. Reframe.** Three XSH regions have
measured headroom against optimized LLVM: indexed row decode, `indexed_eager_atom_value`, and
startup and frontend. Multiword carry and checksum kernels have more. LLVM closes every one of
those gaps without any new semantic layer, and the causes seen in disassembly are instruction
selection, load forwarding and register allocation. They are Forge optimizer work.

With Crabc's memory functions, matching LLVM on every XSH region would cut Forge's cycles by
8.0% (195.3 to 179.8 Mcycles per pass). That is the ceiling for the ordinary work on these
workloads. Besides early-exit byte scans, which belong in a library routine, two kernels leave a
gap that LLVM does not close either: the checksum carry loop and short copies of bounded length.
They justify a narrow R1 and nothing wider.

## Hot regions

Cycle ratios are Forge / LLVM; above 1 means Forge is slower. Profile rows come from 10
interleaved sampling passes and have no confidence interval. Other rows are 15 interleaved pairs
(7 for `xsht check`) with a bootstrap 95% interval.

| Region | LLVM | Forge | Ratio | Share of Forge cycles | Cause seen in disassembly |
|---|---|---|---|---|---|
| XSH indexed row decode (`ExprView::decode*`) | 12.52 Mcyc | 14.10 Mcyc | 1.13 | 7.2% | reloads of fields just stored and in both arms of a branch; spills |
| XSH `indexed_eager_atom_value` | 6.41 Mcyc | 10.63 Mcyc | 1.66 | 5.4% | samples gather on a wide load of a struct just written in pieces; both builds do this, Forge with two loads for LLVM's one |
| XSH startup and frontend | 30.12 Mcyc | 33.18 Mcyc | 1.10 | 17.0% | not isolated to one pattern |
| `xsht check dev/main.xsh`, whole process | | | 1.12 [1.10, 1.13] | 100% | same code as the row above, measured separately |
| 256-bit add, x86-64 | | | 2.12 [2.11, 2.12] | kernel | `add; setb; movzx; add; setb; or` per limb where LLVM emits `adc` |
| 256-bit add, x86-64-v3 | | | 2.45 [2.44, 2.46] | kernel | same |
| Internet checksum, x86-64 | | | 2.21 [2.21, 2.22] | kernel | same |
| Bit-field repack, x86-64-v3 | | | 1.46 [1.45, 1.46] | kernel | shift and mask pairs not folded; vector loop not interleaved |

The XSH rows use Crabc's memory functions. Inlining differs between the compilers and moves
cycles between named functions, so the single-function row is weaker evidence than the region
rows, and those are weaker than the total. The kernels are synthetic: no fleet profile here shows
a carry chain or a checksum as hot.

## Matrix

| Suite | Cells | Cycle ratio, geometric mean |
|---|---|---|
| XSH development, stock musl | A, B | 1.00 |
| XSH development, Crabc memory functions | part of D, E | 1.10 |
| XSH held-out, stock musl | A, B | 0.93 |
| `xsht check` | A, B | 1.09 |
| `bench/programs` (three are held-out) | A, B | 0.91 |
| realworld and synbench, held-out | A, B | 0.65 |

- Forge retires about 26% more instructions than LLVM on XSH in both libc configurations.
- The libc decides the XSH result. Musl's `memcpy` costs the LLVM build 21.1 Mcycles per pass and
  the Forge build 11.7; with Crabc's the two cost 8.5 and 9.6, and Forge goes from parity to
  1.10. A stock-musl comparison overstates Forge for a Crabc consumer.
- Cells D and E are partial: only `memcpy`, `memmove`, `memset` and `memcmp` came from Crabc.
- XSH `.text` is 5.1% larger with Forge, with 1.26 times the stack loads and 1.56 times the stack
  stores. These are static counts through `rsp` or `rbp`, used as a proxy for spills.

## Distance to a hand-written bound

Each bound computes the same function and returned the same results. Ratios are cycles of the
compiled loop over the hand-written one built by the same compiler.

| Kernel | LLVM / hand | Forge / hand |
|---|---|---|
| checksum, x86-64 | 2.2 | 4.8 |
| add256, x86-64 | 0.8 | 1.9 |
| copy of 0 to 32 bytes, Crabc memcpy | 2.6 | 1.5 |
| copy of 0 to 32 bytes, stock musl | 22.9 | 8.6 |
| escape scan, 1 KiB | 8.3 | 10.8 |
| delimiter scan, 1 KiB | 16.6 | 14.3 |

The scans are not an opportunity for XSH: its JSON writer already scans 16 bytes at a time by
hand. The hand-written 256-bit multiply was slower than compiled code and is left out; the
hand-written add was slower than LLVM's, so it bounds Forge only.

## Which existing pass captures what

`ablation.tsv` holds Forge instruction counts with one pass disabled (x86-64-v3).

| Opportunity | Captured today by | Remaining gap |
|---|---|---|
| Carry chains | nothing; `carry_store` forwards loop-carried stores and is unrelated | no carry-in in the IR; the two overflow results are not matched to `adc`, which Forge's x86 backend already encodes for `i128` |
| Short copies | `small_copy`, up to 16 bytes | 17 to 32 bytes still calls libc |
| Constant-size copies | x86 lowering, up to eight vector moves, the limit its comment gives for LLVM | none found |
| Record fields re-read after a store | `cse` and `memcpyopt` in part | forwarding and load hoisting across joins |
| Bit-field and counting loops | `loop_vectorize` | interleaving and mask folding |
| BMI1 and BMI2 scalar forms | no selection found in the x86 lowering | `blsr`, `bts`, `tzcnt`, `andn` in the allocator and bitmaps |
| Early-exit byte scans | nothing, and not LLVM either | use a library routine |
| Asterinas `id-alloc` | `cse`, `licm` | none: 0.97 to 1.08 of LLVM natively |

## Verification inventory

| Tool | Covers | Does not cover |
|---|---|---|
| `forge-ir` verifier | structure, types, dominance, declarations; after each pass with `FORGE_VERIFY_EACH_PASS` | whether a rewrite preserves meaning |
| `forge-interp` | integer, float, vector, calls, unwinding; traps on object bounds, stack provenance, dead slots | fences are no-ops; atomics run on one thread with ordering ignored; volatile is an ordinary access; no alignment faults |
| `progen` random programs | control flow, loops, memory, `i128`, `v128`, overflow pairs, calls | atomics, fences, volatile and `invoke`; 256- and 512-bit vectors are not among its documented program types |
| Pass, native differential and encoding tests | per-pass rewrites, compiled against interpreted, encodings against external tools | flag liveness and clobbers as a stated contract |
| No-fallback tests | refusal without opt-in, whole-archive Forge objects, linked helpers | an optimized freestanding kernel |

Nothing in the tree models EFLAGS, MMIO or DMA, memory ordering, or the meaning of encoded bytes,
and there is no solver-backed check. z3 5.4.1 from the Alpine 3.25 package (SHA-256
`963fcb76e2ba9b03d47f83219060e52b6a24f2fb98d08782a06d145dc6973ff3`) runs unpacked on this host
without installation. Lean was not found.

## Proposal for R1

1. **Pure integer: add with carry and subtract with borrow.** Compare three arms: today's Forge, an
   x86 matcher for the existing pair of overflow results, and an IR operation with carry-in. The
   matcher is expected to reach LLVM, since LLVM does it without a new operation. Keep the
   operation only if it beats the matcher on the checksum loop, where LLVM is also far from the bound.
2. **Exact memory: copy of a length known to be at most 32 bytes.** Compare `small_copy` as it is,
   `small_copy` raised to 32 bytes, and a copy that carries its bound. All libc memory work is 4.9%
   of Forge's XSH cycles, which caps the gain there. Constant-size copies are already inline.

Stop R1 if the ordinary arm is within noise of the new form for both operations. Fix the XSH
regions as normal Forge work whatever R1 decides.

| Lane | Owns | Must not edit |
|---|---|---|
| Contract | `crates/forge-codegen/src/{isa,triple}.rs`, `crates/forge/src/lib.rs` | IR, optimizer, proofs |
| Semantic | `crates/forge-ir`, `crates/forge-interp`, `crates/forge-opt`, `crates/forge-x86_64/src/lower/ops.rs` | contract files, proofs |
| Verification | `research/meta-isa/proofs/`, `research/meta-isa/kernels/` | `crates/` |

The x86 lowering file is outside the plan's semantic lane and needs the coordinator's agreement.

## Limits

- Busy host: paired ratios only. `perf-gate-ready` passed on both sides for `programs`,
  `xsh-crabc`, `xsh-held-out` and `frontend`, and around the profiles. It failed on at least one side
  for `kernels` and `xsh`, and on both for `kernels-v3`, `kernels-crabc`, `cargo` and `compile-cost`.
- Four more runs of each kernel suite also failed the gate. `runs.tsv` keeps the first. Across all
  five, the 256-bit add, checksum and bit-field ratios moved by at most 0.01; the escape scans moved
  by up to 0.24, so no conclusion rests on them.
- Asterinas was measured only through `id-alloc` built natively. Its optimized kernel and guest are
  blocked: the freestanding lane bypasses Forge's optimizing pipeline.
- Not measured: Crabc's allocator paths and syscall wrappers, its held-out `memmem` and `qsort`, the
  Asterinas held-out crates and frame and heap allocators, curve25519 beyond a field-multiply kernel,
  peak RSS, and frontend and cache counters.
- `linux_modules_full` reads the live `/proc/modules`, so its outputs differ between runs, and
  `real_wc` needs a different working directory. Both were left out.
- `llvm_passes_s` and `finish_codegen_s` in `compile-cost.tsv` are rustc's phase timers on a busy host;
  its instruction column does not depend on load.

## Reproduce

```sh
h=research/meta-isa/harness.sh
$h snapshots && $h toolchain && $h manifest
$h build                 # data/hashes.tsv
$h build-xsh && $h build-crabc
$h ablate                # data/ablation.tsv is this as ratios to the first column
$h shape                 # data/shape.tsv
$h compile-cost          # data/compile-cost.tsv
$h run xsh-crabc 15 >raw.tsv && $h summarize raw.tsv   # data/runs.tsv, one block per suite
$h profile xsh-crabc 10  # data/regions.tsv
```
