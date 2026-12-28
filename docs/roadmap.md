# Forge roadmap

Forge's scope and boundaries are set by the [charter](charter.md). This roadmap tracks the
`forge-critical-path` campaign: promote a reviewed Forge backend through native XSH and
Asterinas/Laputa workloads with no LLVM fallback. LLVM stays the default and the rollback
reference until a consumer is qualified on published bytes.

## Status

Updated 2026-12-28.

### Linux runtime ownership

1. **P0, opt-in static PIE.** Forge owns the abort-only Rust sysroot and
   provider check. Crabc must supply Rust CRT, libc and allocator objects.
   Crabc's default product still links C mimalloc; this profile uses its
   Rust allocator instead. XTTY and Ghostty's software terminal, built with
   this profile, give the same 140 cases and 65 frames as their reference
   builds on native Linux arm64 and x86-64. XSH has not been switched.
   Require parity from each consumer on both before changing its defaults.
2. **P1, Rust unwinding.** Programs and a standard library compiled by
   Forge pass Crabc's static recovery check on native Linux arm64 and
   x86-64, at O0 and O3, with C and Zig frames in the stack. It covers
   cleanup, caught panics, the panic hook and backtraces. Run it with
   `unwinder/static_recovery.xsh` in Crabc, passing the Forge backend and
   sysroot through `--rustc-arg`. Shared objects, hardened builds and
   malformed unwind tables are not covered, so preserve the existing unwind
   profile.
3. **P2, Buildlib.** After qualification, publish the matched plugin,
   sysroot and Crabc product through Buildlib with provider evidence.
   Consumer pin changes remain separate.

Run `tests/run_crabc_abort.sh` for map controls. For a real probe set
`CRABC` to the verified extracted static product, `PLUGIN` to the absolute
backend path and `TARGET` to `x86_64-unknown-linux-musl` or
`aarch64-unknown-linux-musl`. Use the matching nightly with rust-src and
llvm-tools. Set `FORGE_TOOLCHAIN=nightly-2026-11-09` for the XSH plugin.
The default is Forge's nightly. Run
`scripts/forge-sysroot.sh .work/tmp/fresh-output crabc-abort` with a new
output directory. Inspect `build.log`, `codegen.log`, `probe.trace` and
`probe.map` there. The map requires Crabc's Rust allocator. The ELF check requires relative
relocations, no imported symbols, PIE, immediate binding and RELRO. Only
a successful link and audit install `lib/`. Use a new output for each build.

For a Cargo consumer, set `FORGE_CARGO_BUILD` to its absolute target
`release/build` directory, `FORGE_DEPS` to this sysroot's target lib directory,
`CRABC_LIB` to its `crabc` directory and `FORGE_TOOLS` to the matching host
rustlib bin directory. The linker writes the map and trace beside the actual
link output. The consumer must audit both, including any embedded objects
from other languages. The XTTY entry point is `scripts/build-forge.sh`.

This profile uses `-Zunstable-options -Cpanic=immediate-abort` throughout.
It skips panic hooks and their diagnostics. Ordinary abort retains
`_Unwind_GetIP` and `_Unwind_Backtrace` even without the backtrace feature.
Rust std still needs the Rust unwind crate's metadata. The probe rejects
live unwind objects and supplies no native unwind library. Remove local
panic-handler localization once the Crabc product stops exporting its
private handler.

### Compiler and release work

- **Upstream v0.2.4 (2026-12-25):** merged at its exact release commit `8df6d5b6`. The fork
  still builds the backend for `nightly-2026-11-09` and `nightly-2026-11-13` only, not for
  stable 1.101.0.
- **Overlapping `Cell` copies:** upstream v0.2.3 compiles a copy between overlapping `&Cell`s
  as if they could not overlap, when an identical function takes `&mut` and the two merge.
  Upstream fixed it in #1779 (`12606fc4`), which the fork has had since its merge of
  `f1f01fa1`. A differential test of 144 such copies at O1, O2, O3 and Os found 8 wrong at O2,
  O3 and Os with v0.2.3, and none with the fork before or after this merge. No release of this fork had the bug: those before
  `cafe56d2` have no v0.2.3 code. `a_copy_between_cells_does_not_inherit_noalias_from_a_merge`
  in `source_tests.rs` keeps it fixed.
- Starting point is main. #10 is closed; #16 superseded it. #17 is superseded by upstream
  8afd854d, which made the ARM heuristic opt-in. Do not merge #17, and never stack both
  variants. #18 (optimizer, packed SLP, ARM JSConv) stays off the critical path unless a
  retained change fixes a demonstrated consumer failure.
- The x86-64 Linux producer baseline at `86af30ed` passed workspace tests, clippy,
  both target modes, the freestanding and CPUID probes, and two clean publisher
  builds with identical archives and manifests. Native aarch64 Linux and a
  repeat with the compiler fixes are still required.
- [#31](https://github.com/laputa-systems/forge/pull/31) establishes the new
  compiler-builtins census. Its link map covers the live providers in the fixture.
  A stock member inside a correctly named archive can evade a path check. Compare
  each emitted object with its archive member, including the stack assembly, and
  check ABI facts at lowering time where the function types are available.
  Keep [#21](https://github.com/laputa-systems/forge/issues/21) open.
  The historical census at
  0feb2d65 cannot be replayed, for three reasons:
  - Its plugin build (2c861358) is lost.
  - Its narrow capture's environment was never written.
  - Its init archive does not regenerate byte for byte.

  Decision: establish a new census baseline with today's backend. Keep the old census as
  historical evidence only, and never edit expected hashes to fit new output.
- CI and release timing (2026-12-18, [#40](https://github.com/laputa-systems/forge/pull/40)): the
  checks run as parallel jobs and `CI result` was green 7.4 minutes after the trigger on a warm
  rerun (11.2 minutes with 60 to 250 seconds of runner queue, which an account-wide hosted slot
  limit adds and the layout cannot remove). The Linux release archives are built in CI, in jobs
  off `CI result`, and promoted by the release after verification, so a green commit is a published
  Linux release about a minute after its archives finish: 11 to 12 minutes from the push, against
  57 minutes. The optimized x86-64 musl build, 8.3 to 10.7 minutes on hosted runners, is the floor;
  building the plugin and the CLI side by side did not shorten it (9m00 against 8m52 in turn).
  A change that touches only prose runs no build, test or archive job (`scripts/ci/changed-paths.txt`) and releases nothing. Every check is listed once in
  `scripts/ci/checks.txt`; a check that is missing, repeated or failed fails `CI result`.
- Slice 3, part A: in progress on xsh `feat/forge-linux-dist`. This is Linux
  `XSH_CODEGEN=forge` selection for dist.
- Slice 3, Crabc fixtures: owned by the XSH gate-fixtures lane. It fixes the unquoted
  adapter path and the provider-specific skip reasons that made run 49791551215 NO-GO.

## Slices

Run each slice in a fresh, isolated checkout. Every LLVM/Forge pair must use the same locked
source, features, CPU, profiles, linker and fixtures. Each Forge build runs with:

- `FORGE_NO_LLVM_FALLBACK=1`, and `--no-store --no-llvm-fallback` on the CLI;
- incremental builds, build wrappers and store reuse disabled.

Save per-target rustc invocations, plugin loads and hashes for every build. Do not
substitute a cross-build, emulation or cache hit for native execution.

1. **Freeze a producer baseline.** Run `cargo test` and clippy, then
   `scripts/release/buildlib.sh` in the publisher Alpine image for x86_64 and aarch64
   musl. Prove the freestanding x86 opt-in with `tests/run_x86_none.sh`: it must refuse
   without the opt-in and succeed with it. Repeat after every producer fix.
2. **Compiler-builtins archive.** Close the live gaps in the native compiler-builtins
   archive for `x86_64-unknown-none`, one failing group per change:
   - Start from the census baseline.
   - Then build a positive whole-archive mode that covers all 16 Rust units plus the
     stack assembly, and audit sections, relocations, symbols, ABI and ownership.
   - Reject missing, duplicate, stock, mixed-ABI or substituted objects.
3. **XSH and Crabc Linux pairs.** Explicit Linux `XSH_CODEGEN=forge` builds dist from the
   exact mounted install. Default dist, Darwin and coverage builds stay LLVM. Prove each
   pair on native x86_64 and aarch64 Linux by running these with LLVM and then Forge:
   `cargo dev dist`, then `release test-runner`, `release smoke` and `release package`.
   Then compare the packaged binaries. For Crabc, hold Forge fixed and vary Crabc against
   stock musl in the existing promotion workflow.
4. **Asterinas guest.** Build the PVH kernel through OSDK with the slice 2 archive, cold
   and twice. The two builds must be byte-identical. Audit the final link back to the
   slice 2 archive. Boot the paired TCG runner and Firecracker on KVM. Replay the XSH
   step 4 cases with the slice 3 executables.
5. **Laputa lifecycle.** Run one R10 successor lifecycle on the Asterinas candidate through
   the same receipt and activation path as Linux. Bind the guest kernel and the
   Crabc-linked Forge XSH hashes to reviewed inputs.
6. **Publish and promote identical bytes.** Publish through Buildlib only after slices 1–5
   pass. Compare the published archive, manifest and installed hashes with the qualified
   artifacts, then update consumer locks. Linux compiler promotion stays separate from the
   Crabc default promotion.

Slices 1–4 can run in parallel. Slice 5 waits for 3 and 4; slice 6 waits for 1–5.

## Decisions

- Before dispatching release automation, the owner confirms the connected sentry runner
  and its trust path. The Linux archives publish as soon as they are built; the Darwin archive and the refreshed
  `SHA256SUMS` are added to the same release when the Darwin build finishes.
- Windows is opt-in and experimental. Forge tests do not run on macOS hosts. The Darwin
  release build runs in an emulated macOS, with one smoke program.

## Separate research campaign: future Rust development stack

Owner authorized 2026-12-18. **Not started; manually activated.** See the full
[rust-stack-research campaign](rust-stack-research.md) for the pinned donor set,
parallel spikes, correctness and performance contracts, and decision gates. Evaluate
independent Rust semantic frontends (RA/rustd and Blaze), Cargo-free Buildlib
orchestration, and item-granular reuse against the existing rustc + Forge baseline.
This is strategic research, not a dependency of slices 1–6 or authorization to
change production compilers, consumer pins, or release machinery.

## Separate research campaign: MetaISA

**Owner authorized and started 2026-12-19.** R0, R1 and the first R4 checkpoint are
done; the evidence is on the research branch under `docs/research/meta-isa/`.

- **R1: no new IR operation.** Ordinary lowering of carries, countdown loops and short
  copies took `add256` to half and `checksum` to about a quarter of their previous cycles.
  XSH's instruction counts did not move, and it still retires 20% to 33% more than with LLVM.
- **R4: NARROW.** Making every allocation and copy in XSH free would save 5% to 21% of its
  instructions, and a provider contract could remove only an unmeasured part of that.
- **Next:** check whether the hot `memcpy` calls in `fmt_batch` and `json_lines_batch` have
  sizes known at compile time. If they do not, stop R4. R2 and R3 wait for a measured gap
  that ordinary passes cannot close.

This is a
strategic compiler/runtime co-design campaign, independent of the production
`forge-critical-path` and Rust development stack research.

The authoritative [MetaISA research plan](meta-isa-research.md) specifies the
research references, pinned control revisions, experiment design, ownership,
correctness model, performance budgets, and decision gates. Implementation and
evidence live on [`research/meta-isa`](https://github.com/laputa-systems/forge/tree/research/meta-isa);
reconcile the canonical plan into that branch on activation while preserving
the pinned baseline. Forge leads, [Crabc](https://github.com/joshuarli/crabc/blob/main/docs/roadmap.md#separate-research-metaisa-compiler-runtime-co-design)
is a first-class co-design participant, and XSH and Asterinas are downstream
qualification workloads. The
[fleet campaign](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#campaign-metaisa-research)
coordinates activation and the cross-repository boundary, not a duplicate work queue.

| Slice | Deliverable |
| --- | --- |
| R0 | Matched optimized Forge/LLVM controls, real fleet profiles and a quantified opportunity census. |
| R1 | Minimal semantic execution-contract vertical slice: pure integer and exact memory operations, validated lowering, legal native code. |
| R2 | Offline reusable superoptimization recipes and measured CPU cost model; no solver on the normal compilation path. |
| R3 | Bounded joint selection/scheduling/allocation and a sealed internal-ABI experiment; each compared with simpler alternatives. |
| R4 | Crabc provider-bound semantic contracts, exact copy extent and allocation/lifetime pilot; synthetic provider starts alongside R1, real integration follows evidence. |
| R5 | Held-out XSH/Crabc workloads and separate Asterinas kernel/userspace qualification, AArch64 portability pilot and GO/NARROW/STOP verdict. |

Use the existing Forge IR, machine representation, interpreter, LTO and native
emitter first. A new IR layer or public ISA is not an assumed deliverable.
The first checkpoint is R0 plus R1, with independent validation, cost-model
calibration and a synthetic Crabc identity negative test. The initial
continuation targets are at least 10% hot-kernel throughput gain, 5% held-out
kernel and XSH CPU-dominated gains, no unexplained semantic/ABI differences,
and no more than 5% normal compile wall/RSS overhead, against the qualified
optimized controls defined in the plan. Distinguish actual evidence, bounded
proofs, and hypotheses; publish negative results and retain narrow wins even if
the architecture is rejected.

Do not start automatically, change consumer pins or defaults, expand target
support, introduce production solver dependencies or consume critical-path
capacity without owner activation. Existing Forge qualification, CI budgets,
release gates and Crabc promotion rules remain unchanged. Production adoption
requires a separate owner decision and existing qualification evidence.

### Hardware-backed memory tagging (MTT / MTE)

Owner requested 2026-12-19; **parked, manual activation**. See the
[research brief and pinned source register](research/meta-isa-memory-tagging.md).
Forge leads a small compiler/Crabc/Asterinas co-design investigation once a
conforming executable target and a real consumer are identified. This is an
independent hardening hypothesis, not a reopening of R1/R4's rejected ideas or
an authorization to build an additional IR. Preserve the critical path, existing
runtime defaults and all qualification gates.
