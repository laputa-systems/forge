# FKC-01 vertical slice: Forge provider path with real Kache hits

Branch `rsr/fkc-forge` (source of the consumer-locked release f69f1891 plus one commit). Only the `forge` CLI changed; the release plugin is used unmodified. Charters read: [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md), [Forge charter](../../charter.md). Context: [receipt evidence](receipt.md) (research branch), R2 steering in [rust-stack-research](../../rust-stack-research.md) section 9.

Result in one line: with `FORGE_ARTIFACT_PROVIDER=<kache>`, a seed build at path A and a fresh-target build at a different path B with an empty `FORGE_STORE` restored 3/3 (fixture) and 25/25 (kache-protocol) units from a private Kache store; the fixture executable is byte-identical to the seed and to a `--no-store` Forge oracle with LTO active (565520 B), and the native tests pass. Six negative cases failed closed with correct output. The restore costs about 1.7x the wall and CPU of the local Forge store on this 25-unit workload.

## Pins and environment

| Item | Value |
| --- | --- |
| Forge base | f69f189183dca49437143aad9144c8ffb0cbc62e (branch point); plugin `librustc_codegen_forge.so` and stock `bin/forge` from the extracted read-only release (sha256 prefixes: plugin 71afc2dd638ae491, stock forge 42e0e42090adaba0) |
| Forge CLI under test | `cargo +nightly-2026-11-13 build -p forge-tool --release` (the repo's `rust-toolchain.toml` pin, rustc 1.102.0-nightly 8eb778d04), `RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER=`, private `CARGO_TARGET_DIR`; sha256 prefix 8573658d1208098c; run with the **release's** plugin and toolchain `RUSTUP_TOOLCHAIN=nightly-2026-11-09` (rustc 5b7b37aef), `FORGE_BACKEND=<plugin>` |
| Protocol check | `__FORGE_BACKEND_ID` is the receipt lane's `forge:blake3-bb5ae79807dc...bf27e` (the provider's `backend` field). Same plugin, two binaries: stock release forge built the fixture into a Forge store; the modified forge then hit 3/3 on that store with a fresh target and produced the identical executable (sha256 e14a1aa8261a...) , so K1 and the `__FORGE_*` environment are unchanged. `forge doctor` with the new binary: pass (host, toolchain, linker). The release's own packaging smoke test (`scripts/release/buildlib.sh`) was **not run**; the two checks above are what stands in for it. |
| Kache | branch `rsr/fkc` commit 03f2e2c50d688342140433f5a28458b5cfd1bbe3 ("feat(artifact): prototype forge receipt put/get (FKC-01)"), exported with `git archive`, `cargo +nightly-2026-11-09 build --release --bin kache` and `--bin kache-engine`, wrapper unset, private target. `kache` is a launcher that execs `kache-engine`; both must sit together (without the engine the provider exits 1 and Forge compiles normally, observed). |
| Workloads | (1) kache 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 `kache-protocol --lib` tests: `forge test --frozen --no-llvm-fallback --no-host-macros -p kache-protocol --lib --target x86_64-unknown-linux-musl -j2 -- --test-threads=1` (25 units; `--no-llvm-fallback` is the flag form of `FORGE_NO_LLVM_FALLBACK=1`); (2) `research/rust-stack/r2/receipt/fixture` (copied from the research branch) `forge build --release --target x86_64-unknown-linux-musl --no-llvm-fallback --no-host-macros` (LTO auto: `.forge-lto` sidecar) |
| Linker | global config: clang with `-B/usr/local/libexec/mold` (as in the receipt lane; lld does the link), identical in every arm |
| Host | shared Alpine host; load average 36 to 88 during runs (other agents), see the `load` column in the records. All timings descriptive. |

## Contract as implemented (Forge side)

Enabled only by `FORGE_ARTIFACT_PROVIDER=<path>` (non-empty). The wrapper removes the variable from its environment on first use (rustc and the plugin never see it, and it is excluded from K1 through `FRONT_END_ONLY_ENV`, so enabling it does not change any key).

- **Key**: unchanged K1 computation. The provider "key" is the key Forge stores the unit under: K1 when rustc's stderr is only artifact notices, else the rendered key derived from K1 (`stored_under`). On lookup both are tried, K1 first (two `artifact get` calls on a plain miss).
- **Backend id**: `__FORGE_BACKEND_ID` (`forge:blake3-...`) for units the plugin compiles; the literal `forge:llvm` for units LLVM compiles (build scripts when host macros are off, everything under `--llvm`). `KACHE_TRUSTED_BACKENDS` must list both.
- **put** (after Forge's own `put` has stored a successful compile): builds a unit dir with `receipt.json` (schema `forge-receipt/1`, key, backend, crate, target = host triple, outputs with name/blake3/size/exec/role) plus: every manifest output under its flat name (roles rlib, rmeta, forge-lto, dylib, exe, other), Forge's manifest text as `forge-manifest.txt` (role `manifest`), and any dep-info/stderr/stdout replay blob too big to be inline in the manifest as `replay-<blake3>` (role dep-info or other; none occurred in either workload, the code path is untested). Runs `<provider> artifact put <dir>`. Exit 0 stored; exit 3 or anything else: one-line `forge: warning: artifact provider: put for <crate> not stored: ...`, the build output is unaffected.
- **get** (before compiling, replacing the local-store lookup, S3 L2 and single-flight): `<provider> artifact get <backend> <key> <tmp>/u`. Exit 4 without the word "corrupt" is a silent clean miss; exit 4 with "corrupt", exit 3, exit 1, spawn failure or any signal: one warning and a normal compile (no second key is tried). On exit 0 Forge checks the receipt against the request (schema, key, backend), the directory against the receipt (exactly the listed files, all regular, flat names), the manifest against the receipt (every manifest output present with the same digest, size and exec flag; the receipt lists nothing else), then ingests each blob into the scratch store (the ingest re-hashes it against the manifest digest) and writes the manifest **last**. The existing lookup then runs on that scratch store unchanged: `inputs_match` re-checks the K2 inputs (sources, `env!` values, generated files) and `restore` verifies each output again while publishing it into `--out-dir`, with the unchanged replay of diagnostics and dep-info. A K2 mismatch is a miss.
- **Local store unused, by code**: in provider mode `run_unit` uses `Store::new(<per-process PrivateDir under TMPDIR>)` instead of `FORGE_STORE`; the directory is removed when the unit finishes. Every Forge store file therefore lands in the scratch store and the real `FORGE_STORE` is never touched by a unit (shown below: 0 files after every provider run, with `FORGE_STORE` pointing at an empty per-run directory).
- **Kache daemon**: not needed. `artifact get/put` are synchronous CLI calls (verified: no socket or daemon appeared in the runtime dirs of the seed, restore, negative and cost runs; a daemon only started when I ran `kache stats` by hand, and I stopped it).

## Diff summary

`git diff --stat f69f1891..rsr/fkc-forge` (code): 3 files, +297 -3.

| File | Change |
| --- | --- |
| `crates/forge-tool/src/artifact_provider.rs` (new) | 265 lines: `Provider::{fetch, put}`, `stage`, role mapping, `active()` (reads and removes the env var) |
| `crates/forge-tool/src/wrapper.rs` | +34 -3: `FRONT_END_ONLY_ENV` gains `FORGE_ARTIFACT_PROVIDER`; `run_unit` picks the scratch store and runs get-then-compile in provider mode; `put` hands the stored unit to the provider after `write_manifest` |
| `crates/forge-tool/src/main.rs` | +1: `mod artifact_provider;` |

Not run: `cargo test -p forge-tool` (no new unit tests; the end-to-end runs below are the evidence).

## Commands

All under `research/rust-stack/r2/fkc-forge/` (`SCRATCH` private, `helpers/` copied into it; `FORGE_ROOT` = extracted release; fixtures in `$SCRATCH/fix` and `$SCRATCH/ksrc`):

```
PEXE=<kache> SCRATCH=<s> PKIND=kache slice.sh OUT fx,neg      # fixture seed/restore/oracle + 6 negatives   -> records/slice-fixture-neg.tsv
PEXE=<kache> SCRATCH=<s> PKIND=kache slice.sh OUT kp,ctl      # kache-protocol seed/restore/oracle + empty-store control -> records/slice-kp-control.tsv
PEXE=<kache> SCRATCH=<s> PKIND=kache cost.sh  OUT 6          # restore cost, 6 interleaved rounds        -> records/cost*.tsv
```

Each provider state is a private `KACHE_CACHE_DIR` under the scratch, `KACHE_RUNTIME_DIR`/`KACHE_SOCKET_PATH` under `~/.s/rsr-fkc-forge/`, `KACHE_CONFIG` an empty private file, `KACHE_HOST_CONFIG=` (host layer off). The slice scripts were first debugged against a POSIX sh fake provider (not committed, results not used here); every number below is from real Kache 03f2e2c5. All exit codes are `rc` rows in the records.

## Vertical slice results

| Step | Fixture (3 units) | kache-protocol `--lib` (25 units) |
| --- | --- | --- |
| `--no-store` Forge oracle, path A | rc 0, exe sha256 e14a1aa8261a..., 565520 B (LTO active), prints `fx tag=default gen=7 features=base compute=7745749036603777171` | rc 0, 8 passed |
| Seed, path A, empty Kache, empty `FORGE_STORE` | rc 0, hit 0 miss 3, Kache holds 3 entries (`kache list`: build_script_build, fx_lib, fx_bin, profile `forge-receipt/1`), Forge store 0 files | rc 0, hit 0 miss 25, Kache 25 entries, Forge store 0 files, 8 passed |
| Fresh target, path B, empty `FORGE_STORE` | rc 0, **hit 3 miss 0**, warnings 0, Forge store 0 files, same output line, 565520 B | rc 0, **hit 25 miss 0**, 8 passed, same 8 test names/results (hash 7678a163fa4c) |
| Restore vs seed | executable byte-identical | all 42 compiled artifacts identical (name-normalised sha256 list) |
| Restore vs `--no-store` oracle | executable byte-identical (seed too) | tests identical; **4 of 42 artifacts differ**: rlib+rmeta of `kache-core` and `kache-format` (the known store-vs-`--no-store` rlib/rmeta difference of receipt.md O2, cause still not investigated; every executable and test result agrees) |
| Control: provider on, Kache store empty, path B | n/a | hit 0 miss 25 (so the 25 hits above came from the seeded private store) |

Kache-side evidence: the entries are in the private store (`kache list` in `records/kache-list-kp.txt`, store path private). `kache list` shows HITS 0 for every entry and no events are logged: `artifact get` does not update Kache's hit counters or event log in this prototype, so hit counts here are Forge's (`forge: hit <crate>` lines) corroborated by the empty-store control, not Kache's.

## Negative cases (fixture; each against its own freshly seeded private Kache, restored into a fresh target at path B unless noted)

| Case | Setup | Observed | Output |
| --- | --- | --- | --- |
| backend not trusted | `KACHE_TRUSTED_BACKENDS=forge:llvm` (plugin id missing) | rc 0; 3 compiled; 6 one-line warnings (get exit 3 `refused` for the unit, then put refused); Kache holds 0 entries | exe equals oracle (565520 B) |
| flipped byte in a stored `.forge-lto` blob in Kache's store | seed, flip one byte of the blob in `store/blobs/..` | fx_lib: get exit 4 "corrupt" -> 1 warning, recompiled; build script and fx_bin hit (hit 2 miss 1) | exe equals oracle |
| deleted `.forge-lto` blob | seed, remove the blob | Kache reports a clean miss (exit 4, not "corrupt"; Kache evidently treats the entry as absent when a blob is missing), no warning; fx_lib recompiled (hit 2 miss 1) | exe equals oracle |
| source edit (`fx-lib` literal) | seed at A, edit, build | same K1, K2 input digests differ: fx_lib and fx_bin miss, build script hits (hit 1 miss 2); compute value changes to 10122376102712107955 | exe equals the `--no-store` oracle of the edited source |
| `--llvm` against a Forge-seeded Kache | seed with Forge, then `forge build --llvm` | hit 0 miss 3 (no cross-hit); entries 3 -> 6 | exe 566096 B equals the `--llvm --no-store` oracle |
| compile failure | edit makes fx_lib fail (E0061) | rc 101, diagnostic printed; entries 0 -> 1, and the one entry's crate is `build_script_build` (compiled before the failure); no fx_lib or fx_bin entry | n/a |
| (unplanned) `kache-engine` missing next to `kache` | provider exits 1 for every call | one warning per get and put, builds finish correctly, store untouched | correct |

## Cost (descriptive: 6 interleaved rounds, SP/PS alternating, `taskset -c 8-15`, same fresh-target restore of the 25-unit workload; load average about 36 so noisy)

S = stock release `forge` + local Forge store seeded by it. P = modified `forge` + FKC-01 provider (real Kache), empty `FORGE_STORE`. Both arms: same outcome every round (25 hits, 0 misses, 8 tests passed). CPU = user+sys of the whole process tree (the provider calls are in the tree). No Kache daemon ran in P, so daemon CPU is 0 by construction.

| Metric | S (Forge store) | P (provider) | Paired P/S |
| --- | --- | --- | --- |
| wall median (s) | 0.36 | 0.62 | median 1.66, range 1.47 to 1.98, P slower in 6/6 |
| CPU user+sys median (s) | 0.53 | 0.88 | median 1.64, range 1.53 to 1.75, P higher in 6/6 |
| max RSS median (KiB, largest process) | ~50400 | ~50400 | equal |
| store on disk after seeding | 37652 KiB (Forge store) | 37932 KiB (Kache private store, includes its index) + 0 files in the Forge store | about equal |
| target after restore | 38560 KiB | 38552 KiB | equal |

Seed (cold, single, 22.8 s S vs 23.0 s P wall, load 37 to 41) shows no visible put overhead at this size. With 6 rounds this is descriptive only: the direction is clear and consistent, the size is not a benchmark. Likely sources (not measured): two process starts per unit (launcher then engine), a second `get` for the rendered key never happens on a hit, and one extra copy of every blob through the scratch store.

## Which Forge store machinery the provider path made unused

Unused in provider mode for units (the scratch store is built and removed per unit): `v2/units` manifests and `v2/blobs` of `FORGE_STORE`, the write lock and gc lock, `v2/tmp`, in-flight single-flight locks (so concurrent builds of one unit are not de-duplicated), `stats.log` (`forge` hit counts still print from the session log), `--explain-misses` key records, S3 L2 fetch/put, and `__FORGE_LTO_CACHE`'s directory (now under the scratch store; never created by these workloads). Unchanged and still touching the real store/home: LLVM-only markers and the host-macro generation log (not exercised: `--no-llvm-fallback`, `--no-host-macros`), `FORGE_HOME` probe/plugin caches, cargo fingerprints, `.forge-ids`/`.manifest-reader` tokens in the target. Not unused: K1 and K2 computation, `inputs_match`, `restore`, the path remap, `.forge-lto` hardlink/copy policy, and diagnostics replay.

## Limitations and open points

- One variant per K1: Forge normally keeps several K2 variants under one K1. The provider keeps one entry per (backend, key); a put with different content replaces it. Observed: after the source edit, restoring the original source misses fx_lib again (flip-flop), while fx_bin (its own key) still hits.
- Hits are not counted in Kache's index or event log by `artifact get`; `kache list` HITS stays 0.
- Two provider calls per plain miss (K1 and rendered key), and each call starts two processes; no timeout on a hung provider; no retry.
- Portable incremental sessions (`FORGE_STORE_INCREMENTAL=1`) are not supported with the provider (their pointers would name the removed scratch store). Not run.
- `replay-*` blobs (large diagnostics or dep-info) are implemented but no unit in either workload produced one: untested.
- Concurrent builds, interrupted restore (SIGKILL) and provider hangs were not run with the provider.
- Cross-binary compatibility was shown only for the fixture (one store, one workload); `doctor` warns that the plugin has no marker (also true for the stock binary).
- Kache's receipt crate name must be a valid crate name; a Forge unit with an unusual name would be refused at put (not observed).

## Disk

Peak scratch about 1.5 GiB (targets, two Forge builds, Kache build); all arm targets, the Kache and Forge build directories and the private Kache stores were deleted after the records were taken; `/` available stayed above 22 GiB.
