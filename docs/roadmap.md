# Forge roadmap

Forge's scope and boundaries are set by the [charter](charter.md). This roadmap tracks the
`forge-critical-path` campaign: promote a reviewed Forge backend through native XSH and
Asterinas/Laputa workloads with no LLVM fallback. LLVM stays the default and the rollback
reference until a consumer is qualified on published bytes.

## Status

Updated 2026-12-16.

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
  `SHA256SUMS` are added to the same release when the macOS build finishes.
- Windows is opt-in and experimental. Forge tests do not run on macOS hosts beyond the
  Darwin release build and package.

## Separate research campaign: future Rust development stack

Owner authorized 2026-12-18. **Not started; manually activated.** See the full
[rust-stack-research campaign](rust-stack-research.md) for the pinned donor set,
parallel spikes, correctness and performance contracts, and decision gates. Evaluate
independent Rust semantic frontends (RA/rustd and Blaze), Cargo-free Buildlib
orchestration, and item-granular reuse against the existing rustc + Forge baseline.
This is strategic research, not a dependency of slices 1–6 or authorization to
change production compilers, consumer pins, or release machinery.

## Separate research campaign: MetaISA

Owner authorized 2026-12-19. **Not started; manually activated.** See the
[MetaISA research campaign](meta-isa-research.md) for the pinned baselines,
semantic execution contracts, verified lowering and offline superoptimization,
microarchitecture-aware region optimization, and Crabc compiler/runtime co-design.
This work is independent of the Rust-stack research and production qualification;
no new release, consumer pin or default is authorized. Retain only measured and
validated improvements. Research branch: `research/meta-isa`.
