# Rust development stack R1

**Keep Cargo and rustc. Work on reuse, capacity and the actual long compiler phases first.** The existing architecture already exposes most of the credible gain on the tested loop: keep rustc incremental data local to each worktree; restore verified immutable outputs across worktrees with Kache; retain Forge as the separately qualified fleet backend. Buildlib should provide one locked environment and invoke these products, not become another resolver, jobserver, or cache. There is a genuine typed readiness projection and sealed native replay, but no evidence it should become a production executor.

R0 established feasibility. R1 separates claims by measured scope and fixes an instrumentation error before drawing any performance conclusions. No production pins, main branch, releases or consumer defaults changed. This is a research checkpoint; remaining non-promotion evidence gates are listed below.

## What changed the decision

1. Incremental off → on strongly helped real edited-source native test loops, not no-op runs. A same-host edit loop and a fresh target with an immutable cache seeded are different products.
2. The warm Kache protocol diagnostic rebuilt only one of 28 Cargo units. Cargo elapsed to dispatch that rustc unit was 29.9 ms; the unit ran 845 ms, with 516 ms before codegen, 78 ms in codegen and 232 ms in link. The prefix is not synonymous with all Cargo overhead or all removable work. Testing/output after compilation remain separate.
3. The codec diagnostic exposed a different constraint: four dirty units, and a ready integration-test compilation waiting for an occupied Cargo job slot. Until the last compile, the instrumented pair took 1.371→0.521 s. One root test unit's observed codegen interval fell from 787 to 66 ms. Incremental shortened the queued work; the ~631→130 ms wait is not evidence the scheduler was idle.
4. Actual immutable caching worked across a fresh second worktree with zero target outputs. Same-source restore registered 28 local hits (and four passthroughs), same nine test IDs and the same cached static ELF bytes as the seed. The controlled Rust source edit registered 27 hits and one miss and produced a different ELF with the expected changed behavior. The separate plain-Cargo build at the same worktree passed the same native tests, but plain and cached ELF hashes differed. Each plain artifact contains 82 occurrences of the local registry prefix; each restored counterpart contains 82 of the normalized `/kache/.cargo/registry/` prefix instead. That is a direct remapping witness, not a claim it explains every changed byte. Cross-path equality only applies to this cache-seeded replay; causation for the plain artifact difference is not assumed.
5. In the separate fresh-target benchmark with seeded immutable state, median plain Cargo was 10.562 s vs 0.225 s with Kache, with a 0.019–0.095 paired cached/plain range over 10 balanced pairs. Each restored 28 local action matches, no cache misses, four passthroughs and 36.8 MB logical restored bytes. A new feature forced one compiled miss while 27 actions still restored. This is a local warm-store result with no daemon running, not a cold-cache, remote-store, or different-toolchain latency claim.
6. The finer rustc diagnostic makes the frontend distinction concrete: the instrumented Kache body's type/MIR checking spans were 335/566 ms without incremental state and 56/21 ms with it (compiler total 1.898/0.879 s). The sum of the two named warm checking spans is at most 8.8% of that compiler action; the MIR label is not borrow checking alone and these are not exhaustive or necessarily disjoint spans. Warm macro expansion remained 166 ms and link 229 ms. The earlier pre-codegen window alone badly overstates what a replacement checker could avoid.
7. A direct job-budget intervention also matters: four instead of two Cargo jobs on the same four CPUs reduced the last-unblock wait in a diagnostic shot (193→1 ms), but the 10 matched uninstrumented codec body pairs were 646→708 ms median and four jobs won only 3/10. Peak sampled group RSS rose 320→436 MiB and median waited-process CPU grew 0.949→1.186 s. One trace is not a reason to increase fleet concurrency settings.
8. The direct native action replay verifies matched static executable bytes and generated outputs at fixed paths, not how to produce commands or dynamic instructions without Cargo. Executing a frozen receipt is simply a narrower problem.


## Calibrated matched results

Each repeated row is 10 AB/BA pairs with actual native test execution or a compile-time rejection and no test launch on observed failure. Checked valid variants match test IDs, source and lock hashes, selected artifact roles and rebuilt-unit sets within each pair. Values are per-arm median command wall on the same four guest CPUs. Compare within each row only: Kache is static musl; the independent XSH-codec workspace is GNU.

| Workload / action | Incremental off | Incremental on | Paired ratio (range) |
|---|---:|---:|---:|
| Kache no-op | 44.2 ms | 41.4 ms | 0.448–1.352 |
| Kache private body | 1.636 s | 0.826 s | 0.419–0.659 |
| Kache public constant | 1.583 s | 0.734 s | 0.439–0.536 |
| Kache shared dependency | 1.723 s | 0.860 s | 0.390–0.554 |
| Kache invalid, E0382 | 1.209 s | 0.466 s | 0.334–0.458 |
| Kache repair | 1.602 s | 0.869 s | 0.481–0.640 |
| XSH-codec no-op | 0.310 s | 0.314 s | 0.932–1.131 |
| XSH-codec private body | 1.357 s | 0.689 s | 0.441–0.629 |
| XSH-codec public constant | 1.679 s | 0.786 s | 0.451–0.572 |
| XSH-codec invalid, E0382 | 0.175 s | 0.089 s | 0.363–0.723 |
| XSH-codec repair | 1.440 s | 0.696 s | 0.417–0.545 |
| Two concurrent Kache worktrees, body makespan | 1.870 s | 1.049 s | 0.452–0.676 |
| Two concurrent codec worktrees, body makespan | 1.779 s | 0.916 s | 0.438–0.661 |

The separate feature configurations and one-shot cold controls are in the raw data. All normal Kache arms run nine native tests. Codec full runs 14, its deliberate reduced-feature configuration runs 3. No-op won't win on these measurements, and warm repeated feature switches aren't an unconditional win (codec ratio 0.426–1.050). Prefetched cold, n=1 per arm: Kache 9.736→9.865 s; codec 13.311→13.585 s. Neither is a cold tuning claim.

"Public constant" is a live semantic interface edit, not a changed memory-layout ABI. "Repair" follows an actual compile failure and produces a changed valid result, not removal of a comment. There is no cache wrapper in these incremental comparisons and no mutable incremental state shared across worktrees. The larger cache result above is a different trial: both arms use fresh target directories and incremental off.

## Full XSH feasibility boundary

On exact XSH `72e987fc`, after locked dependency prefetch/check with no concurrent compilers, a native GNU/LLVM root libtest **built** at Cargo jobs=1 and one rustc frontend/backend job in 244.296 s; the real logical call-depth case passed (1/1, 3,544 filtered). Sampled process-group peak 5.85 GiB; guest MemAvailable minimum 1.35 GiB. Those observations were preserved before a cloud reconnect rolled back the original logs.

A separate cold root build with detailed compiler phase instrumentation at the same job caps was **SIGKILLed** at 244.96 s, after monomorphization partition/allocator setup before compilation/link completion. Sampled peak 5.34 GiB and guest MemAvailable minimum 1.21 GiB do not identify the kill cause or exact cap. Prior phases observed: 28.66 s type checking, 27.33 s MIR checking, 18.18 s monomorphization graph walk; no valid completed per-phase denominator or test from that attempt. Retrying the same native test entrypoints with ordinary disk-backed outputs and fewer diagnostics is a separate feasibility check.

The pinned XSH runtime running Buildlib's actual graph kernel validated the 266-unit root projection and all three 30-unit Kache receipt graphs. It refused an out-of-bounds edge and an actual cycle. Kache generated and changed variants have the same readiness wave widths, yet different actions/results; graph shape is not a portable action key.

The hosted guest exposed nine EPYC 9V74 logical CPUs, about 9.73 GiB RAM, no swap and no visible thermal/cgroup-budget controls. Measurements are local paired observations, not quiet physical-host or fleet-wide qualification. RSS sums may count shared mappings twice. Rustc pass and Cargo traces are separate diagnostic invocations. V3's timeout-polled wait was quantized and is retained only as exploratory data; V4 uses an independent deadline and blocking wait. The 25/75 ms calibration medians are 26.475/76.556 ms with V4 vs 31.894/114.477 ms in V3.

## Architecture

- **Buildlib / environment:** Acquire the exact native host compiler, Cargo, target std, linker, ABI/provisioning image and Forge backend once, digest-verified. Each worktree gets isolated build and mutable incremental state. A possibly portable emitted object is not a reason to share mutable Cargo state or to mix GNU, musl and Crabc ABI identities.
- **Cargo / decisions:** Keep Cargo's lockfile, resolver, features, profile/target/config, host/target/unit semantics, build-script contract, jobserver and pipelining. Use pinned native build-analysis JSONL for phase, fingerprint and scheduling attribution. The typed Buildlib graph adapter can preview a closed unit plan; its full-completion waves are intentionally not a Rust compilation schedule or replacements for metadata-ready edges.
- **Rustc and Forge / correctness:** Keep parse/lowering, traits, borrow checking, MIR and layout/ABI authority in checked rustc. Keep existing qualified Forge codegen where it already ships, and a separate matching LLVM control/rollback. Treat host helper exceptions as explicit policy whose actual compiler provenance is reported, not silent target fallbacks.
- **Kache / reuse:** Restore only verified completed immutable artifacts, with exact action schema, declared/checkable inputs (including generated data and link/sysroot environment), action dependency identities, output contracts and path-remapping policy. Refuse or miss on unsupported bindings. Keep local incremental state available inside a worktree; portable cache vs local incremental tradeoffs need independent target-lifecycle measurements. Don't add another daemon/CAS.
- **One future seam, if earned:** Use a typed Cargo-owned unit/action export with independent metadata- and link-ready dependencies, not a permanent verbose-log parser or a second resolver. Restrict the first adapter to a named locked subset and preserve explicit Cargo fallback as a separate comparison, never hidden within a trial. It must replace concrete work after Cargo+Kache, not add an obligation to reconcile two models.

## Donors and alternatives

- [Cargo's current cross-workspace cache goal](https://github.com/rust-lang/goals/issues/626) is the best long-term native comparator if it matures on a comparable pin; its first hypothetical supported scope excludes build scripts and proc macros. Build-dir stabilization is not proof of cross-workspace cache functionality. [Cargo external build tools RFC](https://rust-lang.github.io/rfcs/2136-build-systems.html) is design reference, not a production interface.
- [cargo-reapi at 3ef047ab](https://github.com/TamedTornado/cargo-reapi/tree/3ef047ab33e66feaf7b3af885a40432ade2f9f60) makes a cleaner wrapper-level comparator than a new executor: retain Cargo, give actions explicit inputs and evidence of relocation, visibly refuse links and proc macro/unsupported native artifact closures. It isn't qualified here. Reuse those conservative ideas without introducing duplicate Kache storage.
- [Mitts v0.5.30](https://github.com/alex09x/mitts/releases/tag/v0.5.30) passing real process-level generated-input 43→47 and compile-only E0382 is useful bounded evidence with separate artifact trees and the same pinned rustc. Its own resolver/executor/store and acquisition still duplicate the fleet. This test does not independently validate any Rust semantic implementation.
- [Reindeer](https://github.com/facebookincubator/reindeer/blob/main/docs/MANUAL.md) and [rules_rs](https://github.com/hermeticbuild/rules_rs/tree/1e9079dab900461a5a6933c8c2794e834b1fdaa7) make the maintenance cost of external graph elaboration concrete. Build-script fixups are not free just because dependencies are locked.
- [rustd](https://github.com/DioxusLabs/rustd/tree/ebcd234a02f769e380875b8b80e18164bba1b353) is a reference for editor-latency and per-function reuse, not an unchecked execution path. [Blaze](https://github.com/indexable-inc/blaze/tree/feca61042d7938ffa6d17dc41ad7f8a78483b289) current standalone architecture must not be evaluated using historical ra-jit coverage percentages. [Relax](https://github.com/makepad/relax/tree/044548143c2c52f8a9b96765ab65a630052bb6fc) can only enter a managed correctness comparison in check-first mode. These are source-inspected, not executable-admitted or licensed-portability claims.

## Acceptance and explicit stops

- Keep distinct readiness gates for byte reproducibility at fixed paths, semantic equivalence across distinct paths, and checked executable behavior. Complete dependency closure and ABI identification precede reuse. No unsupported or hidden fallback is comparable.
- A new executor needs at least 20% plausibly addressable measured path *after* tuned Cargo+Kache or independently demonstrated avoidable recomputation or concrete deletion. Require same checked result, native target, scripts/proc macros, preserved compiler phases and stable resource envelope on two named consumers; aim at 25% cold or 2× warm over that tuned baseline. No results here establish that.
- An alternate frontend needs at least 40% genuinely addressable checked frontend time on representative tuned loops, then exact pre-execution ownership/lifetime/trait/refusal, source-to-native and cross-crate proof. Pre-codegen time isn't that denominator; it includes compilation work that an alternate frontend cannot be assumed to remove. Do not start a replacement frontend by default.
- Full release/profile performance, quiet physical-host reproducibility and static-musl strict Forge against same-host LLVM are separate unqualified gates. Use the exact consumer lock and Linux CI environment and record all backend decisions; do not substitute a newer Forge release or glibc host result. Don't move a consumer pin, release, or delete an existing supported path on this report.

## Reproduction, remaining work and exact strict Forge gate

[Drivers, checksums and sanitized raw evidence](../../research/rust-stack/r1/README.md) live here, including both complete timing matrices, job-budget counterfactual, the same-path sealed replay, typed Buildlib projection, donor check and immutable hit/miss receipts. Do not publish raw Cargo verbose command environments or internal paths.

| Gate | Current result |
|---|---|
| Two paired uninstrumented real sub-workloads and two-client contention control | **PASS**, measured slices only |
| Matched static-musl release-wrapper cache replay across paths plus source/feature invalidation | **PASS**, local-store scope, defined semantic oracle |
| Fixed-path sealed action replay with nonempty generated Rust source and benign refusals | **PASS**, 3×9 tests and 15/15 pre-output refusals, not portable key qualification |
| Real Buildlib typed unit shape and readiness refusal controls | **PASS**, not command elaboration or a metadata-pipelining scheduler |
| Independent Mitts generated-input and Rustc rejection scope | **PASS**, small fixture; no replacement resolver/frontend qualification |
| Native XSH root scope | Earlier focused test **PASS**; cold instrumented compile **FAIL** (SIGKILL); disk-backed recheck **IN PROGRESS** |
| Strict Forge and same-host LLVM on the exact shipping musl XSH suite | **NOT RUN** |
| Broader Kache engine and high-fanout workload qualification | **NOT RUN** on this checkpoint |
| Alternate checked frontend admission and whole-fleet changes | **NOT MET** |

Strict Forge requires the actual XSH consumer lock `release-f69f189183dca49437143aad9144c8ffb0cbc62e` for its amd64 musl archive (SHA-256 `05e4883e14258e27369301c6d77571dd8151109537d965df30a7d0639ad432be`), the exact compiler ABI and verified XSH Linux image manifest `a9c201dd431a9a40e6a7a05fd3b6121de7b87763908a6d95d948c9e11799f984`, and the static-CRT and linker alias flags. The exact image is 1,268 MiB compressed before unpacking, and the suite uses privileged container capabilities this guest does not supply. For the comparative job, require admitted native Linux/harness virtualization, reproducible disk and memory headroom, exact target/linker/profile/features, explicit allowed host-tool backend labels and no silent target fallback. A different target triple, Forge release, GNU host or slacker test subset is not a replacement gate.
