# Rust development stack R2

**Keep rustc and Cargo. Make reuse a lifecycle policy: a new worktree restores verified immutable outputs from a seeded store, then keeps private rustc incremental state for its life. Converge Forge's store onto Kache: Forge declares a closed per-unit receipt, Kache stores, verifies, restores and collects it. A working vertical slice of that design restored every unit through Kache with native tests passing and fail-closed damage handling. Ship it after it reaches the Forge store's safety and cost on a qualified backend, not before.**

Status: R2 complete on the scopes below, 2026-12-18. Research branch only: no main merge, release, consumer pin or default change. Steering: [section 9 of the campaign](../rust-stack-research.md#9-r2-steering--close-strategic-research-prove-reuse-integration) and the owner's R2 review. Prior decision: [R1](rust-stack-r1.md). Read with the [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md) and the [Forge charter](../charter.md).

## Verdict

| Question | Decision | Evidence |
|---|---|---|
| Frontend (F) | Retain rustc. Nothing in R2 reopens R1's gate. | R1 measured |
| Resolver and executor (B) | Retain Cargo for both. Sealed replay and Mitts stay archived evidence. | R1 measured |
| New worktree | Restore from a seeded store. Time to first checked result: Forge store 25.2 → 0.65 s; Kache (LLVM) 48.6 → 4.5 s on kache-protocol and 32.2 → 3.0 s on xsh-codec. All 10/10. | Demonstrated |
| Many agents at fixed capacity | Seeded Kache, 12 ready, 4 admitted on 4 CPUs: makespan ×0.42 (kache-protocol, 10/10) and ×0.34 (xsh-codec, n=5); 1.9× to 2.4× lifecycles per hour including the seed. Four Forge agents sharing one warm store: makespan ×0.33, CPU ×0.25 (10/10). | Demonstrated |
| Edit loop | Keep private incremental state. A store restore without it doubled the first Forge edit (×2.01, 0/10); `FORGE_STORE_INCREMENTAL=1` restores a session that rustc demonstrably consumes and removes the penalty (×0.97 of no reuse). Seeded Kache edits ran 5 to 16% slower than plain Cargo. | Demonstrated |
| Cache ownership | Target: Forge-aware Kache artifact provider (FKC-01). Today: Forge store for Forge units, Kache for LLVM and C/C++. | Vertical slice demonstrated; production form bounded |
| Forge reuse mechanisms to delete | None now. `forge worktree seed` is not redundant (no store, cold store, diverged base). The Forge store's blob, manifest and GC layer becomes deletable when FKC-01 qualifies. | Demonstrated |
| Job budget | One Cargo job per agent and more agents admitted beat fewer agents with more jobs in every block. | Descriptive, n=3 |
| Strict Forge differential | x86-64 musl pilot passes on kache-protocol. Native Linux ARM64, the required XSH gate, is blocked: no such host exists here. The XSH suite needs a privileged container host. | Pilot demonstrated; qualification blocked |

R2 closes the strategic research. What remains is qualification (X1) and the scoped engineering in the [roadmap](#prescriptive-roadmap).

## Winning architecture

One owner per responsibility. The design removes a store; it adds no daemon, scheduler, IR or build framework.

| Responsibility | Owner |
|---|---|
| Resolve, unify features, schedule units | Cargo |
| Check; private mutable incremental state | rustc, per worktree; never shared or stored mutable |
| Lowering, optimization, LTO semantics, `.forge-lto` sidecars | Forge backend |
| Per-unit backend choice, key, closed receipt for every unit Forge drives | Forge front-end |
| Key for LLVM rustc and C/C++ compiles outside Forge | Kache |
| Immutable storage, digest verification, restore, eviction, GC, target GC | Kache |
| Toolchain and tool pins, resource admission | Buildlib |
| Worktree lifecycle (create, retain, retire) | usr |

**The provider boundary.** Forge computes the key and writes a unit directory: the outputs it would store (rlib, rmeta, executable, `.forge-lto`), its manifest (inputs, `rustc-env` values, dep-info, replayed diagnostics) and a `receipt.json` listing every file with blake3 digest, size, exec bit and role, plus the exact backend id. Kache accepts the unit only if the backend id is in an exact allowlist (`KACHE_TRUSTED_BACKENDS`), every listed file matches its digest and size, and no unlisted file is present. On lookup Kache re-verifies every blob and writes the unit atomically or not at all; Forge then re-checks the manifest's inputs exactly as it does for its own store. Kache's existing fail-closed rule for unknown `-Zcodegen-backend` dylibs is unchanged: Kache trusts a receipt from an allowlisted producer, never a dylib by itself.

**Why this and not the alternatives.**

- Trusting the backend dylib inside Kache under-keys backend env and misses `.forge-lto`, which rustc never reports. Kache removed that mode (994b00f2) for this reason.
- Stacking the `forge` and `kache` wrappers gives two keyers that disagree on what a unit is; `forge` replaces any wrapper today.
- Keeping two stores forever keeps two integrity, eviction and GC implementations and stores LLVM units twice when a host runs both kinds of build (42.9 + 37.2 MiB for one scope).
- Moving Forge's keyer into Kache would put backend selection, LTO modes and the lazy-library protocol in a generic cache.

**Lifecycle policy (proposal for usr).**

| Worktree | Policy | Escape hatch |
|---|---|---|
| Ephemeral agent worktree | Fresh private target. Restore from a store seeded once per base revision (a seed pays back after two arrivals): Kache for LLVM, the Forge store with `FORGE_STORE_INCREMENTAL=1` and a `forge store gc --max-size` budget for Forge. Cargo `-j1` per agent; admit up to one agent per CPU of the budget. | `--no-store` (Forge) or an empty `RUSTC_WRAPPER` (Kache) gives plain Cargo |
| Retained worktree | Stable private target with rustc incremental. | Same |
| No store available (cold CI, non-seeded host) | `forge worktree seed` from a checkout built with the same store, or plain Cargo. | n/a |

Admission at 4 CPUs (measured envelope): 1 GiB RAM reserve and 0.25 GiB disk per agent plus the store; admit nothing below 10 GiB free. A cold store never beat plain Cargo for the first arrival (+22% CPU on kache-protocol), so seed before fanning out. `FORGE_STORE_INCREMENTAL` stays opt-in until the store has a size budget: it grew the store 19.7 MB per divergent agent against 1.35 MB without it.

## Evidence

Host: threadripper, native Alpine x86-64, musl 1.2.6, 32 logical CPUs, shared with other agents; load average ranged from 17 to about 1,300. Arms ran interleaved on one fixed CPU set. Outcomes, work counts and CPU are the primary measures; wall times are descriptive unless the paired ratios separate cleanly, and the text says which.

Pins: rustc nightly-2026-11-09 (`5b7b37aefcb5b2fba3c2392bc9065b9e4602d494`, musl host, LLVM 23.1.5); Forge [release-f69f1891](https://github.com/laputa-systems/forge/releases/tag/release-f69f189183dca49437143aad9144c8ffb0cbc62e) x86-64 musl archive `05e4883e14258e27369301c6d77571dd8151109537d965df30a7d0639ad432be`, plugin `71afc2dd638ae491c1cc6aaa6ef9d354d644f49ec2e9fed304f94fbd4c41ddfa` (XSH's locked Forge); installed Kache 2.0.0-rc.2, release-d7e00e2c (`kache` `f13cbb71…0981`, `kache-engine` `02d2b97e…36f4`); workloads Kache `9fdff05299498b03ac3aa608e1f20c5d23a52cb0` (kache-protocol) and XSH `72e987fc3f01e9fdc62b629a0389040da5b5db96` (xsh-codec). The rustc commit and musl host match the Forge archive, which R1's GNU host lacked.

| Lane | Report | Question |
|---|---|---|
| Strict Forge differential, x86-64 pilot | [forge-native](r2/forge-native.md) | R2-C |
| Closed artifact contract | [receipt](r2/receipt.md) | R2-A facts |
| Forge-to-Kache vertical slice | [fkc-slice](r2/fkc-slice.md) | R2-A integration |
| LLVM and Kache agent lifecycle | [lifecycle](r2/lifecycle.md) | R2-B |
| Forge agent lifecycle | [forge-lifecycle](r2/forge-lifecycle.md), [forge-lifecycle-2](r2/forge-lifecycle-2.md) | R2-B for Forge; which mechanisms can go |

### FKC-01 vertical slice

Prototype branches, pushed and never merged: Forge [`rsr/fkc-forge`](https://github.com/laputa-systems/forge/tree/rsr/fkc-forge) (`2631f5fa` code, `2b759b7a` docs; branched at the release source f69f1891 so the unmodified release plugin speaks the same protocol) and Kache [`rsr/fkc`](https://github.com/joshuarli/kache/tree/rsr/fkc) (`03f2e2c5`). Forge: 3 files, +297 −3 (`artifact_provider.rs`, `wrapper.rs`, `main.rs`). Kache: new `src/artifact.rs` with tests, dispatch in `src/main.rs` and `crates/kache-client/src/frontend.rs`, and a one-line fix in `crates/kache-store/src/filesystem.rs`.

| Workload | Seed at path A | Restore at path B, fresh target, empty Forge store | Checks |
|---|---|---|---|
| Release LTO fixture, 3 units | 3 stored in Kache, Forge store empty | 3/3 from Kache | Executable byte-identical to the seed and to the `--no-store` oracle, 565,520 B with whole-program LTO; correct output |
| kache-protocol, 25 units | 25 stored | 25/25 from Kache; 0/25 with Kache's store emptied | 8 native tests pass; all 42 artifacts identical to the seed |

Fail-closed cases, each with correct output: backend not allowlisted (put refused, units compile); a flipped byte in the stored `.forge-lto` (get reports corrupt, the library recompiles, the executable equals the oracle); deleted blob; source edit; `--llvm` against a Forge-seeded store (no cross-hit); compile failure (nothing stored); missing `kache-engine` (warning, normal compile). Kache side: 7 focused tests, `kache-store` 658 tests and clippy pass; `kache gc` reclaims receipt entries. Building the slice exposed a real Kache defect: an entry holding a zero-byte output could never be evicted (fixed on the branch).

Cost of the prototype, 6 interleaved rounds: restore 0.36 → 0.62 s wall and 0.53 → 0.88 s CPU against the stock Forge store (6/6 slower); store size 37.7 vs 37.9 MiB. The overhead is two process launches per unit per call. Not yet handled: one variant per key, no in-flight de-duplication (a shared Forge store's single-flight halved CPU for four concurrent agents), no incremental sessions, no hit accounting in Kache's event log. These define the qualification gates for FKC-02 below.

### Strict Forge differential, x86-64 musl pilot

`forge test --frozen --no-store --no-llvm-fallback --no-host-macros -p kache-protocol --lib` against `cargo test`, fresh targets, `CARGO_INCREMENTAL=0`. Both pass the same 8 tests; an execve audit shows all 15 target-role units compiled by Forge and only the `deser_derive` proc-macro by LLVM; both test binaries are static-pie. Ten edit and input controls match, including E0382 with the same primary span and no test launch. Warm edit-then-test, frontend threads matched: CPU ×0.932 (10/10), wall not separable. `--no-host-macros` still compiled host build scripts and libraries with Forge, contrary to the pinned help; Forge [#42](https://github.com/laputa-systems/forge/pull/42) (`fix/host-macros-contract`) states which backend compiles each unit and tests it.

The XSH suite did not run: `dev/ci_container.xsh` needs `docker run --privileged` on the pinned image and namespace capabilities, and running it natively would weaken it. Native Linux ARM64 is unavailable; the only arm64 host, m1-max, runs macOS, which would exercise Forge's aarch64 backend under the Darwin ABI but cannot stand in for the Linux musl ARM64 gate. The handoff is in [forge-native §6](r2/forge-native.md#6-xsh-at-72e987fc-not-run-blocker).

### Closed artifact contract

Census, Kache behaviour and the Forge store safety matrix: [receipt](r2/receipt.md). The Forge store produced no wrong hit and no partial restore presented as complete across source, feature, build-script env, generated-input and backend mutations, blob damage, and 20 SIGKILLs during restore. Fields a receipt must carry, as observed: unit identity; compiler identity (rustc commit, `librustc_driver` soname, backend digest and per-unit choice, Forge config ids, LTO and lazy-library modes, output-affecting backend env); input digests including generated files and dependency sidecars; every output with digest, size, exec bit and role; replayed diagnostics. Scheduling knobs (`FORGE_THREADS`, `FORGE_CODEGEN_THREADS`, `FORGE_POWER`) must stay out of the key. Linker binary identity for final links is not keyed by either tool and was not tested.

Defects: **D1**, a missing or damaged `.forge-lto` in the target made Forge link without whole-program LTO, silently; Forge [#41](https://github.com/laputa-systems/forge/pull/41) (`fix/lto-sidecar-closure`) refuses such a link. **D2**, Kache documents the removed `KACHE_TRUST_CODEGEN_BACKENDS`. **O1**, `forge` replaces `CARGO_BUILD_RUSTC_WRAPPER` without its usual notice. **O2**, store-enabled and `--no-store` builds differ in workspace rlib and rmeta bytes (executables equal); cause unknown. All were found on f69f1891; recheck O1 and O2 on Forge main.

### Agent lifecycle, LLVM and Kache

[Report](r2/lifecycle.md). Predeclared lifecycle (arrive, first test, three unique body edits, E0382, repair, a shared-dependency or public edit, teardown) for 12 agents mixing short and long lives, original and evolved bases and two divergent branches; identical outcome signatures in every arm.

| Single client, medians, n=10 | Plain Cargo | Kache, cold store | Kache, seeded |
|---|---|---|---|
| kache-protocol: first checked result | 48.6 s | 58.6 s | 4.5 s |
| kache-protocol: edit → test | 2.50 s | 2.80 s | 2.92 s |
| xsh-codec: first checked result | 32.2 s | 36.7 s | 3.0 s |
| xsh-codec: edit → test | 1.65 s | 1.55 s | 1.55 s |

Per kache-protocol cohort block, plain Cargo rebuilt 335 units; seeded Kache did 24 seed compiles, 3 misses, 54 incremental edit compiles and 333 restores of about 3.5 ms each. Kache's built-in adaptive policy already means "restore on arrival, then private incremental", so it is the combined arm. Eviction under a small limit was not exercised (0 evictions; stores stayed under 244 MiB). No remote store exists (Kache removed it in b8505c2b).

### Agent lifecycle, Forge

[First pass](r2/forge-lifecycle.md) and [elimination pass](r2/forge-lifecycle-2.md).

| Median wall (s) | No reuse | Store | Store + `FORGE_STORE_INCREMENTAL` | `forge worktree seed` | LLVM anchor |
|---|---|---|---|---|---|
| First checked result | 25.2 | 0.65 | 0.65 | 6.6 | 27.0 |
| First edit | 2.43 | 5.38 | 2.35 | 2.50 | 2.65 |
| Later edits | 1.70, 1.75 | 1.69, 1.68 | 1.73, 1.73 | 1.80, 1.84 | 1.90, 1.90 |

- **Incremental session consumed.** The `.forge-pending` pointer is materialised into a 17.5 MB session, and rustc's type and MIR checking on the first edit are 5 to 7 times cheaper with a CGU-reuse pass.
- **Divergent bases.** Only the changed crate and its dependents miss; time to first result 5.4 to 7.1 s against 27 to 29 s.
- **Concurrency.** Four agents on one store: identical outcomes, `forge store verify` clean in 26/26, exactly the 30 distinct units compiled; without single-flight they compiled 72 to 77.
- **GC.** `gc --max-size` evicts final links first; the next agent's time to first result steps from 0.56 s to 6.3 s to 13.9 s as eviction deepens, against 31 s with no store.
- **Worktree seed.** Keep it. It is the reuse path with no store (10.4 vs 51.4 s) or a cold store (8.6 vs 54.9 s), and a store hit still re-runs build scripts. It is harmful when the seed source was built without the store (all 25 store hits lost), and it refuses non-git exports.

## Rejected designs

- New executor, resolver, scheduler, CAS, daemon or frontend: R1's gates unmet; the long phases are in rustc.
- Kache trusting a backend dylib; stacked wrappers; Kache owning Forge's keyer (see above).
- Deleting the Forge store or `forge worktree seed` now.
- Store restore without incremental for live worktrees (doubled the first edit).
- Raising Cargo or rustc job counts per agent.
- Making `FORGE_STORE_INCREMENTAL` the default before a store size budget exists.

## Prescriptive roadmap

Each item is a proposal for its owning repository. Classes: **demonstrated** (measured here), **bounded** (feasible on evidence, not built to production), **blocked**, **deferred**.

### Kache (owner: Kache). Transfer to Kache's roadmap.

| Id | Change | Class | Depends on | Acceptance | Rollback |
|---|---|---|---|---|---|
| FKC-01 | Forge receipt provider: `kache artifact put <unit-dir>` and `kache artifact get <backend> <key> <dest>`, admitted only for backend ids in `KACHE_TRUSTED_BACKENDS`; verify every digest and size on put and get; refuse unlisted files; atomic restore or nothing; entries live in `kache-store` and its eviction and GC. Prototype: `rsr/fkc` `03f2e2c5`. | Demonstrated slice | none | The prototype's 7 focused tests and the Forge slice (`research/rust-stack/r2/fkc-forge/slice.sh`) pass on Kache main; `make check` | Revert; Forge falls back to its own store |
| FKC-02 | Make the provider production-grade: an in-process or long-lived call path instead of two process launches per lookup; several variants per key; in-flight de-duplication equal to Forge's single-flight; provider hits in Kache's event log and `stats`. | Bounded | FKC-01, F-FKC | Fresh-target restore no slower than the Forge store at 10 paired rounds; four concurrent agents compile each distinct unit once | Revert |
| K-ZERO | Let entries with zero-byte outputs be evicted (one-line fix in `kache-store/src/filesystem.rs` on `rsr/fkc`). | Demonstrated defect | none | A store test that fails before and passes after | Revert |
| K1 | Remove the `KACHE_TRUST_CODEGEN_BACKENDS` row from `docs/getting-started/configuration.mdx` (D2). | Demonstrated | none | `scripts/check-docs.sh` | Revert |

### Forge (owner: Forge fork)

| Id | Change | Class | Depends on | Acceptance | Rollback |
|---|---|---|---|---|---|
| D1 | Refuse a link whose library module is missing or damaged. | In review: [#41](https://github.com/laputa-systems/forge/pull/41) | none | `tsc` cases in `research/rust-stack/r2/receipt/matrix-fixture.sh` fail before, pass after | Revert |
| HM | State which backend compiles each unit; make `--no-host-macros` match. | In review: [#42](https://github.com/laputa-systems/forge/pull/42) | none | `research/rust-stack/r2/forge-native/hostaudit.sh` agrees with the help | Revert |
| F-FKC | Port the provider (`rsr/fkc-forge` `2631f5fa`) to Forge main behind `FORGE_ARTIFACT_PROVIDER`, including incremental sessions and replay blobs. | Bounded | FKC-01 on Kache main, D1 | The receipt safety matrix (`matrix-kp.sh`, `matrix-fixture.sh`) and the forge-lifecycle-2 protocol pass with the provider; `cargo test -p forge-tool` | Unset the variable |
| F-STORE | Delete Forge's own blob, manifest and GC layer (`forge-tool/src/store.rs`, 10,446 lines) and point Buildlib's `forge-restore`/`forge-save` at the Kache store. | Deferred | FKC-02, F-FKC, X1 on the provider path | Every F-FKC gate on XSH and one more consumer, at cost parity with today's store | Previous Forge release; stores are disposable |
| F-SEED | Warn or refuse when `forge worktree seed` copies outputs not built with the active store (they defeat every store hit). | Demonstrated | none | A test with a `--no-store` seed source | Revert |
| F-INCR | Give `FORGE_STORE_INCREMENTAL` sessions a size budget in `gc --max-size`; then propose it as the agent-worktree default. | Bounded | none | Store growth per agent bounded; first-edit latency stays at the no-reuse level | Env opt-out |
| O1, O2 | Print the wrapper notice for `CARGO_BUILD_RUSTC_WRAPPER`; explain store vs `--no-store` byte differences. | Demonstrated / open | Recheck on main | One CLI test; a minimal reproduction with a cause | Revert |

### XSH, Buildlib and usr

| Id | Owner | Change | Class | Acceptance |
|---|---|---|---|---|
| X1 | XSH, with the Forge qualification campaign | Strict differential on the real build-once and sharded suite: x86-64 pilot, then native Linux ARM64. | Blocked: needs a privileged container host and a native Linux ARM64 host | Both arms complete with full denominators, no target LLVM fallback, matched outcomes |
| B1 | Buildlib | No change now. Buildlib keeps pins and admission; after F-STORE its Forge store actions follow the Kache store. | Deferred | n/a |
| U1 | usr | Adopt the lifecycle policy above for agent worktrees: seed once per base, fresh private target, store restore on arrival, private incremental after, `-j1` per agent, admission envelope, retire with `worktree-retire`. | Bounded: two workloads, x86-64 | A 12-agent replay on the usr host shows the same outcomes as plain Cargo and lower makespan |

Carry X1 into the Forge qualification campaign; it is not a research gate.

## Reproduction

Each lane report lists exact commands, environment and POSIX sh drivers under `research/rust-stack/r2/<lane>/`, with sanitized records beside them. Common setup: native x86-64 musl host; rustup `nightly-2026-11-09`; the Forge archive above checked against the release `SHA256SUMS`; Kache and XSH sources exported at the pins with `git archive`; every Cargo command through the rustup proxy with `RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WRAPPER=` unless the arm is a private Kache with its own `KACHE_CACHE_DIR`, runtime dir, socket and config. The slice additionally builds `forge-tool` from `rsr/fkc-forge` and `kache`/`kache-engine` from `rsr/fkc` (commands in [fkc-slice](r2/fkc-slice.md)).

## Limitations

- One shared host with severe, varying load; wall times are descriptive.
- x86-64 Linux only. Native Linux ARM64 and the XSH suite are blocked; macOS is pending.
- Workloads: kache-protocol, xsh-codec, a two-crate release LTO fixture and a C build-script fixture. Debug and test profiles except the fixture.
- No remote store. Kache eviction under pressure and Forge's background auto-GC were not exercised.
- The FKC slice is a prototype: one variant per key, no in-flight de-duplication, no incremental sessions, not yet on Forge or Kache main.
