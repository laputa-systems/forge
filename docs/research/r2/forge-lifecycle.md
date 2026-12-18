# R2-B: does reuse survive an agent lifecycle on the Forge backend?

Status: sections 1 to 4 were written before the measured run and not changed; sections 5 to 7 are the results. Charters: [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md), [Forge charter](../../charter.md). Context: [R2 steering](../../rust-stack-research.md), [receipt](receipt.md) (Kache cannot cache Forge-backend compiles: every such compile is a passthrough, so the Forge store is the only reuse path for Forge today), [forge-native](forge-native.md).

## 1. Question

For a NEW agent worktree with the Forge backend, which existing Forge mechanism gives the best time to the first checked result and the best edit loop: store, store plus incremental, worktree seed, or none? Does `FORGE_STORE_INCREMENTAL=1` change dirty-edit latency? Is any mechanism redundant with another on this evidence?

## 2. Workload and pins

- kache 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 exported with `git archive`; `-p kache-protocol --lib --target x86_64-unknown-linux-musl -j2 -- --test-threads=1` (8 tests, 25 units); `--frozen` after a prior fetch.
- Forge release f69f1891 x86-64 musl (sha256 05e4883e...432be), `FORGE_NO_LLVM_FALLBACK=1`, `FORGE_OFFLINE=1`; rustc nightly-2026-11-09 (5b7b37ae); env conventions from R2-A/R2-C (`RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WRAPPER=` empty, cargo by toolchain path, global mold/clang linker config identical in every arm, `CARGO_INCREMENTAL` deliberately **unset** so Cargo's default dev/test incremental applies). Driver: `research/rust-stack/r2/forge-lifecycle/{env.sh,lifecycle.sh,run.sh,summarize.sh}`, POSIX sh (no Python, R1 drivers not used).
- Host: native Alpine x86-64, shared; every command pinned with `taskset -c 8-15`; `/proc/loadavg` 1-minute value recorded before every step; single client.

## 3. Predeclared lifecycle (one agent)

1. **setup**: a fresh directory from the pinned base export. All arms use `git worktree add --detach` of one private throwaway git repo initialised from the export (uniform; `forge worktree seed` needs a git worktree). The target directory is the fresh `<dir>/target` (no `CARGO_TARGET_DIR`, so Forge's incremental-store paths are workspace-relative).
2. **first**: the test command. Time to first checked result = setup + first (setup includes `forge worktree seed` for FW).
3. **edit1, edit2, edit3**: three unique successive private body edits in `crates/kache-protocol/src/execution.rs` (edit1 adds a private `fn r2_probe() -> u64` and uses it in `compatible()`; edit2 and edit3 change its literal). The literal is `700000 + (rotation*10 + armindex)*10 + k`, unique per arm, rotation and step, so no edit is ever pre-cached. Each edit is followed by the same test command.
4. **bad**: append a use-after-move function to `crates/kache-protocol/src/lib.rs` (E0382); same command; no test must launch. Latency is that of the diagnostic.
5. **fix**: repair = restore the pristine `lib.rs` (the tree returns to its edit3 content); same test command. (A returned-to state is deliberate: an agent undoing an edit is part of the lifecycle.)
6. **teardown**: `du` of `target`, delete the directory, prune the worktree.

Arms (all Forge backend, same flags, same CPUs, except L):

| Arm | Command | Reuse state |
|---|---|---|
| FP | `forge test --no-store` | none; Cargo's default dev incremental as Forge applies it |
| FS | `forge test` | private store `store-fs`, preseeded by one base build in another directory |
| FSI | `forge test` with `FORGE_STORE_INCREMENTAL=1` | private store `store-fsi` (also holds `v2/incr`), preseeded the same way with the variable set |
| FW | `forge worktree seed <seeded checkout>` then `forge test --no-store` | the seed checkout was built once with `forge test --no-store` |
| L | plain `cargo test` (LLVM, no wrapper, default incremental) | none; anchor only, no cross-lane timing claim |

One-off seed costs (FS, FSI, FW seed checkout) are measured and reported separately and also amortised over the 10 agents. Stores persist across the 10 rotations of the run.

## 4. Protocol

10 balanced rotations of the full lifecycle for all five arms. Rotation r runs the arms in the cyclic shift (r-1) mod 5 of FP FS FSI FW L, reversed for r > 5, so each arm holds each position twice. The pilot lifecycle (rotation 0, one per arm, `steps-pilot.tsv`) checked the driver and is excluded.

Reported per arm: setup, first, time to first checked result, edit1..3, bad (E0382 diagnostic latency), fix, lifecycle total (setup through teardown), CPU user+sys, peak RSS of the largest process, target bytes at teardown, store growth, units from store / compiled (`FORGE_VERBOSE=1` summary line), identical test names/results (sorted `test ... ok` lines, checksum) and identical E0382 primary span in every arm. Paired ratios against FP per rotation with range and wins/n. Host load per block stated; descriptive unless the ratios are consistent.

Disk guard: the driver stops if free space drops below 10 GiB; targets are deleted at teardown.

## 5. Results (10 balanced rotations, 50 lifecycles, all exit codes as expected)

Raw: [`steps.tsv`](../../../research/rust-stack/r2/forge-lifecycle/steps.tsv) (one row per step), [`summary.tsv`](../../../research/rust-stack/r2/forge-lifecycle/summary.tsv) (`summarize.sh`), `steps-pilot.tsv` (excluded pilot). Wall times are descriptive on a shared host; **CPU user+sys and the work counts are the primary metrics** (coordinator instruction). Ratios are per-rotation paired against FP; "wins" counts ratios below 1.

**Outcome equivalence.** In all 50 lifecycles every successful test step ran the same 8 tests with the same results (sorted-line checksum identical across all arms and steps), and the `bad` step exited 101 with `error[E0382]` at `crates/kache-protocol/src/lib.rs:377:5` and no test launch in every arm.

**Does Forge enable rustc incremental for workspace units?** Yes, in FP (`--no-store`): execve capture of the first build shows `-C incremental=<target>/<triple>/debug/incremental` on the rustc of `kache_format`, `kache_core` and `kache_protocol` (and the incremental directories were populated, 3.4 to 17.6 MB). With a store (FS/FSI) the docs (docs/engineering-notes.md) say the wrapper drops the flag on the first build of a profile; I did not strace FS, but the FS edit1 penalty below is consistent with it.

**Load.** 1-minute load average at the start of rotations 1 to 10: 954, 1019, 874, 418, 95, 42, 38, 32, 34, 37 (it fell during the run; rotations 1 to 4 are the noisy ones). Every ratio below has the same sign in the quiet half; absolute FP first-test wall fell from 46 s to about 24 s.

### Per-arm medians over 10 lifecycles (wall s unless noted)

| Metric | FP | FS | FSI | FW | L (anchor) |
|---|---|---|---|---|---|
| setup + first test (time to first checked result) | 25.2 | 0.65 | 0.65 | 6.6 | 27.0 |
| of which first test | 25.0 | 0.39 | 0.43 | 6.2 | 26.8 |
| first test CPU user+sys (incl. setup) | 43.1 | 0.95 | 0.93 | 7.35 | 47.5 |
| units from store / compiled in first test | n/a | 25 / 0 | 25 / 0 | n/a (Cargo view: workspace crates rebuilt, deps from seed) | n/a |
| edit1 | 2.43 | 5.38 | 2.35 | 2.50 | 2.65 |
| edit2 | 1.70 | 1.69 | 1.73 | 1.80 | 1.90 |
| edit3 | 1.75 | 1.68 | 1.73 | 1.84 | 1.90 |
| E0382 diagnostic (`bad`) | 1.28 | 1.27 | 1.29 | 1.35 | 1.53 |
| fix (return to edit3 content) | 1.60 | 1.62 | 1.69 | 1.65 | 1.85 |
| edits 1 to 3 summed, wall | 5.78 | 8.64 | 5.82 | 6.17 | 6.39 |
| edits 1 to 3 summed, CPU | 5.82 | 8.78 | 5.95 | 6.17 | 6.60 |
| lifecycle total wall (per-agent, excl. one-off seed) | 33.7 | 12.1 | 9.8 | 15.4 | 36.6 |
| lifecycle total CPU | 51.4 | 12.6 | 9.9 | 16.2 | 57.1 |
| peak RSS of largest process (MB) | 460 | 303 | 282 | 303 | 466 |
| target at teardown (KB) | 73260 | 65856 | 66196 | 73248 | 72558 |

Paired ratios vs FP (median, range over 10 rotations, wins/10):

| Metric | FS | FSI | FW | L |
|---|---|---|---|---|
| time to first checked result (wall) | 0.025 (0.019 to 0.035), 10 | 0.026 (0.019 to 0.043), 10 | 0.243 (0.196 to 0.288), 10 | 1.10 (1.01 to 1.26), 0 |
| first test CPU | 0.022 (0.021 to 0.023), 10 | 0.022 (0.020 to 0.023), 10 | 0.171 (0.159 to 0.183), 10 | 1.14 (1.05 to 1.18), 0 |
| edit1 wall | 2.09 (1.84 to 2.63), 0 | 1.01 (0.70 to 1.37), 4 | 1.02 (0.87 to 1.27), 5 | 1.08 (0.95 to 1.30), 2 |
| edits 1 to 3 wall | 1.46 (1.21 to 2.00), 0 | 1.00 (0.78 to 1.32), 5 | 0.98 (0.88 to 1.29), 5 | 1.14 (0.89 to 1.30), 1 |
| edits 1 to 3 CPU | 1.46 (1.26 to 1.70), 0 | 1.01 (0.82 to 1.24), 4 | 1.00 (0.89 to 1.19), 6 | 1.13 (0.95 to 1.27), 1 |
| edit2 / edit3 / bad / fix wall | all medians 0.9 to 1.15, ranges cross 1, wins 2 to 7 of 10: not separable from FP | same | same | L slower in 7 to 9 of 10 (ratios 1.1 to 1.26) |
| lifecycle total wall | 0.34 (0.29 to 0.43), 10 | 0.26 (0.23 to 0.31), 10 | 0.44 (0.34 to 0.50), 10 | 1.11 (1.03 to 1.22), 0 |
| lifecycle total CPU | 0.24 (0.21 to 0.26), 10 | 0.19 (0.17 to 0.20), 10 | 0.31 (0.28 to 0.33), 10 | 1.13 (1.09 to 1.16), 0 |

### One-off seed costs (one cold build each, load about 1240 to 1310, 8 CPUs)

| Seed | Wall s | CPU s (user+sys) | State size |
|---|---|---|---|
| FS store base build (25 units stored) | 53.3 | 48.0 | store 37.6 MB |
| FSI store base build (25 units + incremental sessions) | 46.6 | 47.8 | store 63.5 MB (about 25 MB more blobs, `v2/incr` 60 KB of records) |
| FW seed checkout (`forge test --no-store`) | 54.4 | 48.9 | seed checkout target 63.5 MB |

Amortised over the 10 agents, adding the seed to each lifecycle total (wall, CPU): FS 12.1 + 5.3 = 17.4 s, 12.6 + 4.8 = 17.4 s; FSI 9.8 + 4.7 = 14.5 s, 9.9 + 4.8 = 14.7 s; FW 15.4 + 5.4 = 20.8 s, 16.2 + 4.9 = 21.1 s; FP 33.7 s, 51.4 s. A seed costs about one cold first test (FP first test about 43 CPU s), so every mechanism pays back from the second agent. Store growth over the 10 lifecycles: FS and FSI 0 to 4 KB per lifecycle (edits are not stored: the incremental dev compile of a workspace crate is "not stored at all" by default, and FSI logs `miss kache_protocol ... incremental`, `0 added to the store`); the stores end at 37.6 MB and 63.5 MB.

## 6. Answers

1. **Best time to first checked result for a new Forge-backend worktree: the store (FS or FSI).** 0.65 s median (0.5 to 1.4 s) against 25.2 s for no reuse: 25 of 25 units restored, 0 compiled, CPU 0.95 s against 43 s, 10 of 10 wins, ratio 0.025. Worktree seed (FW) gets 6.6 s (ratio 0.24): it only gives the registry dependencies and Cargo still compiles the workspace crates (`kache_format`, `kache_core`, `kache_protocol`). The LLVM anchor L is 27.0 s, comparable to FP (not a cross-lane claim). The store hit also works at a different path (the seed was built in another directory), as R2-A found.
2. **Edit loop: store and seed make no difference after the first edit; FS alone makes the first edit worse.** edit2, edit3, the E0382 diagnostic and the repair are 1.3 to 2 s in every arm and not separable from FP (ranges cross 1.0). Plain FS has a first-edit penalty: edit1 median 5.38 s against 2.43 s (ratio 2.09, 0 of 10 wins, +3 s, CPU 1.46x over the three edits), because its first build is compiled without `-C incremental` and the first edit therefore compiles the crate in full while filling the incremental cache (inferred from the documented behaviour and the `miss kache_protocol ... incremental` log, not from an strace of FS).
3. **Does FSI's incremental reuse change dirty-edit latency? It removes FS's penalty and does nothing beyond that.** FSI edit1 is 2.35 s (ratio to FP 1.01, range 0.70 to 1.37, 4/10 wins) against FS 5.38 s; FSI edits 1 to 3 sum equals FP (1.00). The dirty-edit latency of FSI therefore equals that of an incremental FP build; the cached incremental session is not faster than the session FP builds itself in its own first build, because the edit loop here is dominated by compiling one crate plus linking and running the tests, and FP's own first build already left an incremental cache. FSI costs about 26 MB more store and 0 to 4 KB per lifecycle; its first-test time is the same as FS. Whether a lazily materialised session was actually used in FSI edit1 (the pending-pointer path) I did not verify directly; the latency equals FP's.
4. **Redundancy.** On this evidence the store restore makes worktree seed redundant for a workspace whose dependencies are in the store: FS/FSI first test is 10 times faster than FW and cheaper in CPU (0.95 against 7.35 s). FW is useful only where no store exists (no-store arm): it cuts first-test wall by about 76 percent and CPU by 83 percent against FP, and its later edits equal FP. FW's target is the same size as FP's (73.2 MB; the seed is cloned or copied) while FS/FSI targets are 10 percent smaller. The store and `FORGE_STORE_INCREMENTAL` are not redundant with each other: FSI is the store plus the incremental-session reuse that repairs FS's first-edit penalty, so with a store the choice is FSI over FS. A policy order is: FSI when a store is available, FW when only a seed checkout is available, none otherwise.
5. **Limits.** One workload (8 tests, 25 units, a 68 KB-source crate), debug test profile, single client, edits to one crate, the store seeded at the same commit (a store seeded from a different commit than the agent base was not run), Forge pinned to f69f1891 (FSI exists there as `FORGE_STORE_INCREMENTAL`, found by `strings` and docs/cli.md at a later source commit, and behaved as an opt-in), wall noisy (load 32 to 1019). The `fix` step returns to edit3 content, which never hits the store because dev edits are not stored. Forge's default frontend threads (`-Zthreads=4` on units with at least 150 kB of source, per R2-C) applies to FP/FS/FSI/FW but not L. Unproven: ARM64, release profile, behaviour of stores shared by concurrent agents, GC.

## 7. Reproduction and cleanup

`WT` = this worktree; exports as in section 2. `git archive 9fdff052... | tar -x -C .work/base`; `.work/gitrepo` = git init + commit of the export; seeds: `lifecycle` env `env.sh WT FSI`/`FS`/`FW` run `run_arm` once in `.work/seeds/<name>` (git worktrees of `.work/gitrepo`); then `sh research/rust-stack/r2/forge-lifecycle/run.sh WT 1 10` and `sh .../summarize.sh .../steps.tsv`. Targets, stores, seeds and worktrees under `.work/` were deleted after the run; no process started by this lane survives.
