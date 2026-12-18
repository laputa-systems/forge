# R2-B: does reuse survive an agent lifecycle on the Forge backend?

Status: **predeclared design** (written before the measured run; results sections are added after it and the design below is not changed). Charters: [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md), [Forge charter](../../charter.md). Context: [R2 steering](../../rust-stack-research.md), [receipt](receipt.md) (Kache cannot cache Forge-backend compiles: every such compile is a passthrough, so the Forge store is the only reuse path for Forge today), [forge-native](forge-native.md).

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
