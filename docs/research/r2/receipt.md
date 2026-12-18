# R2-A executable evidence: Forge/Kache closed artifact contract

Scope: facts only, for the coordinator's R2-A design. No API proposals beyond the field list in section 7.
Charters read: [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md), [Forge charter](../charter.md). Campaign context: [R2 steering](../rust-stack-research.md), [R1](rust-stack-r1.md).

## 0. Pins and environment

| Item | Value |
| --- | --- |
| Forge | release-f69f1891 x86-64 musl archive, sha256 `05e4883e...432be`; `bin/forge` + `lib/librustc_codegen_forge.so` (extracted read-only; private `FORGE_HOME`/`FORGE_STORE` in scratch) |
| Backend identity seen by the wrapper | `__FORGE_BACKEND_ID=forge:blake3-bb5ae798...bf27e`, `__FORGE_RUSTC_COMMIT=5b7b37ae...` |
| Toolchain | nightly-2026-11-09, rustc 1.102.0-nightly 5b7b37aef, host/target x86_64-unknown-linux-musl, LLVM 23.1.5 |
| Kache | installed 2.0.0-rc.2 (`kache` sha256 `f13cbb71...0981`, `kache-engine` sha256 `02d2b97e...36d4`); source 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 (exported with `git archive`) |
| Workloads | kache 9fdff052 `kache-protocol --lib` (25 units, debug test profile, `--target x86_64-unknown-linux-musl`, `-j2`, `--test-threads=1`); release fixture `research/rust-stack/r2/receipt/fixture` (`fx-lib` with build.rs + `fx-bin`; release profile without an `lto` key, so `FORGE_LTO=auto` whole-program mode applies to the executable per docs/cli.md and docs/architecture.md; confirmed: `.forge-lto` sidecar written, binary 565520 B vs 566096 B LLVM) |
| Link | clang driver; the process that actually links is `ld.lld` in all arms (the global `-B/usr/local/libexec/mold` argument is passed but mold is not executed). Same in every arm. |
| Wrapper isolation | `RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WRAPPER=` empty for every non-Kache arm; cargo run as `/home/josh/.cargo/bin/cargo` with `RUSTUP_TOOLCHAIN`; plain-cargo arms pass `RUSTFLAGS=-Clink-arg=-B/usr/local/libexec/mold [-Zcodegen-backend=<plugin>]` (env RUSTFLAGS replaces the config rustflags) |
| Host | shared; load average 17 at start, 480 to 880 during the cost block (other agents). All wall times are "shared host, load L", descriptive. |

Reproduction (all under `research/rust-stack/r2/receipt/`, `SCRATCH` private, `FORGE_ROOT` the extracted release): `arms-census.sh OUT` (section 1), `matrix-fixture.sh OUT`, `matrix-kp.sh OUT` (needs `KSRC`; `PHASES=mut,dmg,fail,kill`, `KILL_DELAYS`), `cost.sh OUT N` (section 4). Raw sanitized records are in `records/`. `shim/rustc` is a logging rustc used as `FORGE_RUSTC` or `RUSTC_WRAPPER`; it records rustc's own `--json=artifacts` notifications. Existing R1 drivers were not used. Caveat: in the Forge census arms (i-*) the logging shim is `FORGE_RUSTC`, so Forge computed `__FORGE_SYSROOT` from the shim's directory; the file sets are unaffected, and the matrix and cost arms do not use the shim.

## 1. Output closure census (release fixture; kache-protocol for the Forge debug path)

Method: `strace -f -qq -e trace=%file,%process` around the whole command; reduced by `strace-writes.awk` (kind W/R, exe, op, path); before/after listings of target, `FORGE_HOME`, `FORGE_STORE`; rustc's reports from the shim log; `.d` content from the stored manifests. Arms: **i-cold** and **i-hit** (`forge build`, empty then seeded store, fresh target), **ii-plugin** (plain cargo + `-Zcodegen-backend=<plugin>`, no `FORGE_*`), **ii-plugin-lto** (same plus `FORGE_LTO=1`), **iii-llvm** (plain cargo, LLVM). Records: `records/census/*`. kache-protocol census: `kp-i-cold`, `kp-i-hit`.

Set comparison "files in target after the build" vs "paths rustc reported as artifacts" (fixture, excluding cargo's fingerprint, run, lock files):

| Arm | rustc reported | target files | in target, not reported by rustc |
| --- | --- | --- | --- |
| i-cold | 7 | 17 | `.forge-lto`, `gen.rs`, `target/<triple>/release/fx-bin` + `.d` (cargo uplift), 7 `.forge-ids/*` files |
| i-hit | 0 (rustc never ran) | 17 | the same set, plus the 7 reported paths: restored by Forge, not compiled |
| ii-plugin | 7 | 10 | `gen.rs`, cargo's `fx-bin` + `.d` (no sidecar: `FORGE_LTO` is unset) |
| ii-plugin-lto | 7 | 11 | as above plus `.forge-lto` |
| iii-llvm | 7 | 10 | `gen.rs`, cargo's `fx-bin` + `.d` |

"Reported, absent from target after" is empty in every arm. kache-protocol (debug, test): 66 reported, 146 target files; only Forge bookkeeping is unreported (42 `.forge-ids` tokens, 37 `.manifest-reader`, `.forge-fp-scan`); no `.forge-lto` in the debug test profile.

Classification (fixture release, arm i unless noted):

| Path class | Producer | Reported by rustc | Needed for a complete hit |
| --- | --- | --- | --- |
| `lib*.rlib` | rustc (temp archive renamed); Forge then hardlinks it into the store | yes (link) | yes: manifest `out` |
| `lib*.rmeta` | rustc (`rmeta*/full.rmeta` renamed) | yes (metadata) | yes: manifest `out` |
| `*.d` dep-info | rustc | yes (dep-info) | yes: embedded in manifest `dep` (cargo needs it) |
| executable (`fx_bin`, `build_script_build`) | clang + `ld.lld` (`name.tmpXXXX` renamed) | yes (link) | yes: manifest `out`, flag `final-link` for the release executable |
| **`.forge-lto` sidecar** | backend inside the rustc process (`.forge-lto.tmpNNN` renamed) | **no** in any arm | **yes** for fx-lib: stored as a third `out` blob; absent without `FORGE_LTO` (ii-plugin, iii) |
| `*.rcgu.o`, `rmeta*/`, `rustc*/`, `raw-dylibs`, `symbols.o`, `.tmp*.temp-archive` | rustc | no | no: temporaries removed before exit |
| rustc stderr/stdout (JSON diagnostics and artifact notices) | rustc, captured by Forge | n/a | yes: manifest `stderr` and `stdout` records are replayed |
| `OUT_DIR/gen.rs` (generated source) | build-script run (cargo) | no | input, not output: its digest is a manifest `in` entry; `rustc-env` values are manifest `env` entries |
| `fingerprint/*`, `run/*`, `.cargo-*lock`, `CACHEDIR.TAG`, `.rustc_info.json`, uplifted `release/fx-bin` | cargo | no | no: cargo rewrites them after a hit |
| `.forge-ids/*` (+`.manifest-reader`) | forge front-end, in the target | no | target-local identity tokens (digest, key, inode/size/mtime stamp); not in the store manifest. Whether deleting them forces a miss: **not run** |
| `.forge-fp-scan` | forge front-end (debug path) | no | not run |
| `$STORE/v2/{units,blobs,tmp,inflight,stats.log,gc.lock}` | forge | n/a | units are manifests (text, version 2); blobs are content-addressed; `tmp` and `inflight` are scratch/lock |
| `$FORGE_HOME/{cache,scheduler,native-wrappers}`, `$TMP/forge-session-*` | forge | n/a | no (probe cache, CPU/memory slots, session memo removed on exit) |
| `__FORGE_LTO_CACHE` (set to `$STORE/v2/lto`) | backend | n/a | the directory was **never created** in these runs: the whole-program link is covered by the executable unit (`final-link`); the `lto/<key>.o` cache described in docs/architecture.md was not observed |
| `$HOME/.cache/ccache/*/stats*` | clang through the ccache wrapper | no | no, but note: a side effect outside target and store (global state touched by a build) |

Store behaviour observed: `put ... hardlink` for rlib/sidecar blobs (2 links with the target), `copy` for executables; restore hardlinks the rlib and sidecar back, copies executables and rmeta. A manifest (`units/<xx>/<key>/<key2>`) holds: `crate`, `created`, `ms`, optional `final-link`, `in <digest> <path>` for sources and generated files, `env <name> <value>` (build-script rustc-env), `out <digest> <size> <exec-bit> <name>`, `dep` and `stderr` (lz4), `stdout`.

What the backend reads (a key must cover): all from strace of arm i-cold and static inspection.
- Dynamic deps: `readelf -d` of the plugin shows NEEDED `librustc_driver-640d82e8b6e1301c.so` (resolved only inside rustc; `ldd` standalone fails), `libgcc_s.so.1`, musl libc. Forge's plugin-meta cache record binds blake3 of the plugin to the `rustc_driver-640d82e8b6e1301c` soname.
- Sysroot: 39 rlib reads under `.rustup/toolchains/<tc>/lib/rustlib/x86_64-unknown-linux-musl/lib` by rustc, again by `ld.lld` (std rlibs, `self-contained/crtbeginS.o`, `crtendS.o`); the prebuilt std has no `.forge-lto` and is an LTO boundary.
- Linker side: `clang` reads `/etc/clang23/*.cfg` and libLLVM/libclang-cpp; `ld.lld` is the linker.
- Config files read: `~/.cargo/config.toml` (linker, rustflags, rustc-wrapper), `~/.rustup/settings.toml`, `rust-toolchain.toml`, the workspace and package `Cargo.toml`.
- rustc arguments seen on the wrapped command line: `-C metadata`, `-C opt-level`, `-C embed-bitcode=no`, `-C linker=clang`, `-C strip=debuginfo`, `-Clink-arg`, `-Zcodegen-backend=<path>`, `--remap-path-prefix=<workspace>=/forge-workspace` (added by Forge: the mechanism behind cross-path restores), `--extern`, `--check-cfg`, `--cfg feature`.
- Env **names** only (values not recorded; filtered lists in `records/census/*.envnames.txt`). Forge-to-rustc protocol set by the front-end (absent in plain cargo arms): `__FORGE_{BACKEND,BACKEND_ID,CONFIG_ID,HOST_CONFIG_ID,CHECK_CONFIG_ID,RUSTC_ID,RUSTC_COMMIT,SYSROOT,STORE,LTO_CACHE,LTO_CACHE_ID,WORKSPACE_ROOT,HOST,UNWIND,THREADS,LLVM_THREADS,ADAPTIVE_THREADS,RELOCATE,WRAPPER,SESSION,NO_LLVM_FALLBACK,OFFLINE,SCHEDULER*,NATIVE_WRAPPERS,ALLOW_UNSTABLE_REMAP,RUSTC_NIGHTLY}`, plus `FORGE_LTO` (computed `auto`) and `FORGE_LAZY_LIBS` (`0`). Tuning knobs found by `strings` in the plugin (static, not exercised individually): `FORGE_LTO`, `FORGE_LTO_RAW`, `FORGE_LAZY_LIBS`, `FORGE_DYLIB_LTO`, `FORGE_DYLIB_EXPORTS`, `FORGE_CODEGEN_THREADS`, `FORGE_NO_*` debug switches, `FORGE_PGO_*`, `FORGE_AARCH64_*`.
- Key coverage probes (seeded store, same source, one change each; `records` from `fbuild`): `FORGE_LTO=0` miss all 3; `FORGE_LTO_RAW=1` miss 3; `FORGE_NO_CONST_MERGE=1` miss 3; `RUSTFLAGS=-Ctarget-cpu=x86-64-v2` miss lib+bin, hit build script; `--config profile.release.opt-level=3` miss lib+bin; `FORGE_THREADS=1`, `FORGE_CODEGEN_THREADS=1`, `FORGE_POWER=eco` all hit 3 (scheduling knobs are not in the key, consistent with the docs).

## 2. Kache today

Private Kache: `KACHE_CACHE_DIR`, `KACHE_RUNTIME_DIR` and `KACHE_SOCKET_PATH` under scratch and `$HOME/.s/rsr-receipt`, `KACHE_HOST_CONFIG=` (host layer off), private `KACHE_CONFIG`; the installed wrapper started a daemon at the private socket (verified by `kache daemon status` and the config path in `kache stats`). Plain cargo, `RUSTC_WRAPPER=kache`, `RUSTFLAGS=-Zcodegen-backend=<plugin>`, fixture release, two builds into fresh targets.

- Every backend-loading compile is a passthrough: `kache stats --full --format json` `.bypass`: 6 passthroughs, reason `unsupported|rustc codegen backend dylib (-Zcodegen-backend=<path>) may write files kache cannot restore` (fx_lib x2, fx_bin x2 per build plus probes), 6 further `not-a-compile|query / probe`. Nothing from fx_lib or fx_bin was stored: `kache list` shows only the LLVM host `build_script_build` and `build_script_run`, which also account for all 4 events (2 miss then 2 local_hit). Record: `records/kache-bypass-trustoff.json`.
- `KACHE_TRUST_CODEGEN_BACKENDS=1` (documented at docs/getting-started/configuration.mdx:195): the installed binary does **not** honour it. After a daemon restart with the variable set, 6 more passthroughs with the identical reason (count 12 cumulative); the program output was correct and nothing new was stored. Source 9fdff052 has no `trust_codegen_backends` in `src/` (only the two doc mentions remain, and the constant `UNTRUSTED_CODEGEN_BACKEND_REASON` in src/wrapper.rs:7264); commit 994b00f2 removed the config; the `kache` and `kache-engine` binaries contain no `TRUST_CODEGEN` string. The documentation row is stale (a doc defect, not a safety defect). Record: `records/kache-bypass-trust1-cumulative.json`.
- `forge build` with a wrapper set never invokes Kache. Exact messages: `RUSTC_WRAPPER=/home/josh/.cargo/bin/kache` gives `forge: replacing RUSTC_WRAPPER=/home/josh/.cargo/bin/kache for this build (first build populates <FORGE_STORE>)`; the config key gives `forge: replacing build.rustc-wrapper=.cargo/bin/kache for this build (first build populates <FORGE_STORE>)`; `CARGO_BUILD_RUSTC_WRAPPER=kache` printed **no** message in the run (silently replaced). In all three, strace shows no `kache` execve and the Kache event count and passthrough total were unchanged (8 events, 12 passthroughs before and after).

## 3. Forge store safety matrix

Method: `matrix-fixture.sh` (release fixture, LTO) and `matrix-kp.sh` (kache-protocol). Each case builds into the same target path so that byte comparisons are not confounded by the target path; oracles are built from the same mutated source with an **empty store** (so rlib/rmeta are byte-comparable, see below) and the verdict compares run output and artifact sha256 sums, never hit counts alone. The native run assertion on the fixture is the program output (e.g. `fx tag=default gen=7 features=base compute=7745749036603777171`), matched against forge no-store and `forge --llvm`; kache-protocol compares the 8 test names and results. Records: `records/matrix/`.

Reference and equivalence (fixture; kache-protocol agrees unless noted):

| Check | Expected | Observed |
| --- | --- | --- |
| `--no-store` rebuild at the same path | identical bytes | identical (fixture, kache-protocol) |
| LLVM vs Forge outputs | same behaviour | same program output; same 8 tests (kache-protocol bytes differ, as expected for two backends) |
| Cold seed vs `--no-store` | same behaviour | exe and test results identical; **rlib/rmeta of workspace crates differ** (fixture `fx-lib`; kache-protocol `kache_core`, `kache_format`) between store-enabled and `--no-store` builds at the same path, executables identical. Cause not investigated. |
| Restore at same path vs cold seed (fixed-path byte equality) | identical | identical (fixture 3 units, kache-protocol 25 units) |
| Restore at a different source path (cross-path) | equivalent behaviour | hit 3/3 and 25/25; run output and test results identical; every artifact byte-identical to the seed (path remap to `/forge-workspace`). `--no-store` builds at the two paths differ in `kache_core`/`kache_format`/`fx_lib` rlib+rmeta bytes, so cross-path **byte** equality holds only through the store. |
| Restore wall | n/a | kache-protocol 570 ms and 500 ms vs 35 to 39 s cold under load (not a benchmark) |

Mutations (fixture unless noted), expected vs observed; all outputs equal the oracle and all artifact sums are identical to the oracle:

| Mutation | Expected | Observed units (build script, fx_lib, fx_bin) | Output correct |
| --- | --- | --- | --- |
| none (control) | 3 hit | hit hit hit | yes |
| lib body edit | lib+bin miss | hit miss miss | yes (`compute=10122376102712107955`) |
| bin-only edit | bin miss | hit hit miss | yes |
| feature `--features fx-bin/extra` | miss | miss miss miss | yes (`features=extra`) |
| build-script env `FX_TAG_BUILD=zzz` | lib+bin miss | hit miss miss | yes (`tag=zzz`): `env` entries and source digests are in the key |
| generated input (`input.txt` 7 to 9) | lib+bin miss | hit miss miss | yes (`gen=9`) |
| backend `--llvm` against Forge-seeded store | miss, no collision | miss miss miss, 6 units stored; Forge rerun then hit 3/3 and bytes identical to the Forge seed; LLVM rerun hit 3/3 | yes |
| kache-protocol body edit (added test) | 1 miss | 24 hit, 1 miss; 9 tests pass, identical to oracle | yes |
| compile failure, lib | rc 101, nothing stored | rc 101, `E0308`; store 1 unit (the build script) before and after a second failing run; no fx_lib/fx_bin unit | n/a |
| compile failure, bin | no bin unit | rc 101, `E0308`; store has build script and lib, no bin unit | n/a |
| compile failure on seeded kache-protocol store | store unchanged | rc 101; 25 units / 43 blobs before and after | n/a |

Store damage (fixture; kache-protocol agrees where run), each on an independent copy of the seeded store:

| Damage | Setting | Observed | Verdict |
| --- | --- | --- | --- |
| flip one byte of the rlib blob | default | unit miss, recompiled; bytes identical to seed; no message | safe miss |
| same | `FORGE_STORE_VERIFY=1` | miss, blob moved to `v2/quarantine/`, message `quarantined at ...` | safe, reported |
| flip a byte of the executable blob (fixture; kache-protocol test exe and a dependency rlib) | default | miss and recompile; identical bytes | safe miss |
| same | verify | miss + quarantine message | safe, reported |
| flip a byte of the `.forge-lto` blob | default and verify | miss of fx_lib (verify also quarantines); fx_bin hit; final run identical | safe |
| delete or truncate the `.forge-lto` blob | default | fx_lib miss and rebuilt; fx_bin still hit (its own unit holds the final executable) | safe |
| delete rlib / rmeta blob | default | fx_lib miss, rebuilt, identical | safe |
| delete / truncate the executable blob | default | fx_bin miss, rebuilt, identical | safe |
| kache-protocol: delete a dependency rlib / rmeta blob; flip dependency rlib | default | exactly that unit missed (24 hit, 1 miss); 8 tests pass; bytes identical to seed | safe |

Interrupted restore: SIGKILL of the whole `forge test` process tree (cargo, wrapper processes; descendants found by a `ps` walk, no pattern kill) while restoring the 25-unit kache-protocol store into a fresh target: 6 delays from 50 ms to 1.2 s (first pass) plus 14 delays from 10 ms to 140 ms. In 11 of the 20 kills the first run had not yet logged all units as restored; the reruns then restored 25, 21, 1, 23, 22, 1, 0, 11, 13, 2 and 13 units (the units cargo already considered fresh needed nothing). The other 9 landed after restoration (rerun did no new work). No `tmp`/`.forge-tmp` file was left in the target. In all 20 reruns into the **same** target directory: rc 0, 8 tests passed, and the artifact sums are identical to the seed. No partial artifact was presented as complete.

Target-side sidecar damage before a release link (stores off; **defect D1 below**):

| Damage to `libfx_lib*.forge-lto` in the target, then edit fx-bin and rebuild | Observed |
| --- | --- |
| delete, flip a byte, or truncate | rc 0, no warning or error line; fx-lib is not rebuilt (cargo fingerprint is fresh); fx_bin is linked **without whole-program LTO**: 565616 B vs 565520 B oracle, different bytes; program output is correct |

## 4. Duplication and cost (descriptive, shared host)

kache-protocol `--lib` LLVM scope, fresh target, seeded store. Arms: **a** plain cargo with private Kache wrapper (LLVM), **b** `forge test --llvm` with Forge store, **c** `forge test` Forge backend with Forge store. 12 rounds, 6 permutations (balanced orders), `taskset -c 8-15` for every arm, load average 490 to 500 during the rounds (3 to 4 times the CPU count after others' work; busy-host evidence). Same selected outcome in all 36 runs (8 passed). Kache hits 28/0 (28 events include build-script runs), Forge 25/0. Record: `records/matrix/cost*.tsv`.

| Arm | Wall median (s) | CPU user+sys median (s) | Max RSS median (KiB) | Store on disk (KiB) | Target after (KiB) |
| --- | --- | --- | --- | --- | --- |
| a Kache | 0.965 | 0.485 | 89394 | 42872 | 48836 |
| b Forge store, `--llvm` | 0.685 | 0.555 | 50182 | 37216 | 38144 |
| c Forge store, Forge backend | 0.565 | 0.555 | 50168 | 37620 | 38560 |

Paired ratios (per round): wall a/b median 1.62, range 0.47 to 1.92, a slower in 10/12; wall a/c median 1.71, range 1.44 to 2.21, 12/12; wall b/c median 1.11, range 0.84 to 3.67, 8/12 (not separable); CPU a/b median 0.88 (range 0.78 to 0.96), a lower in 12/12. CPU counts only the measured process tree: the Kache daemon runs outside it, so its restore work is not included. RSS is the largest single process. Cold seed (single, same load class): b 49.2 s wall / 51.5 s CPU, c 39.8 s / 46.6 s; a (first, cold) 49.7 s / 55.4 s.

Duplication: a Kache store (a) and a Forge store (b) for the same LLVM scope hold the same 25 compiles twice: 42872 + 37216 = 80088 KiB. Switching the Forge backend (c) adds a third, separate 37620 KiB store for the same sources. Target sizes (`du`, shared inodes counted once per run) are 48.8 MiB for Kache and 38.1 to 38.6 MiB for Forge.

## 5. Defects and observations

- **D1 (Forge, silent degradation; not a wrong output).** A damaged or missing `.forge-lto` sidecar in the target is not detected when cargo considers the library fresh; the executable is linked without whole-program LTO, rc 0, no diagnostic, program output correct. Repro: `bsnap`/`tsc` in `matrix-fixture.sh`: build the fixture release with `forge build --release --target x86_64-unknown-linux-musl --no-store`, delete `target/<triple>/release/build/fx-lib/*/out/libfx_lib-*.forge-lto`, change a literal in `fx-bin/src/main.rs`, run the same command again; compare `fx-bin` size (565616 vs 565520). A closed receipt (digest of every `out` and `dependency sidecar`) would catch it. Not reproduced through the store path: store blobs are digest-checked on restore.
- **D2 (docs).** Kache docs/getting-started/configuration.mdx:195 documents `KACHE_TRUST_CODEGEN_BACKENDS`, removed by 994b00f2; the installed binary ignores it.
- **O1.** `CARGO_BUILD_RUSTC_WRAPPER` is replaced by `forge build` without the message the other two forms print.
- **O2.** Store-enabled and `--no-store` builds produce different rlib/rmeta bytes for workspace crates at the same path (executables equal); cross-path `--no-store` builds differ too. Byte equality across paths therefore needs the stored outputs, not recompilation. Cause unknown.
- **O3.** `__FORGE_LTO_CACHE` points at `$STORE/v2/lto`, which these workloads never created.
- No wrong hit and no partial restore presented as complete were found in any scenario run.

## 6. Not run

`.forge-ids` deletion; `FORGE_STORE_LINK_MODE` variants, `FORGE_STORE_INCREMENTAL`; the `v2/lto` object cache; build scripts that read files outside the manifest; proc-macros (musl host builds them with LLVM); aarch64; XSH or any second consumer; remote store; Kache with a store hit for Forge outputs (not possible today, section 2); timing claims beyond the descriptive ratios above; SIGKILL during store ingest (only during restore).

## 7. Fields a closed receipt carried, as observed

Forge's v2 manifest already records most of these; the rest were read or varied in the runs above.

1. Unit identity: crate name, crate type, package, target triple, host or target role (build scripts and proc-macros are LLVM host units), profile and opt flags, `-C metadata`, features and `--cfg`, `--check-cfg`, edition.
2. Compiler identity: rustc commit and sysroot identity (`__FORGE_RUSTC_ID`/`COMMIT`), `librustc_driver` soname, backend dylib digest (`__FORGE_BACKEND_ID`), backend selection (Forge vs `--llvm`), `__FORGE_CONFIG_ID`, `__FORGE_HOST_CONFIG_ID`, `__FORGE_CHECK_CONFIG_ID`, unwind mode, `FORGE_LTO` mode and `FORGE_LTO_RAW`/`FORGE_LAZY_LIBS`, backend tuning env (shown by misses on `FORGE_NO_CONST_MERGE` and `FORGE_LTO`), RUSTFLAGS, `opt-level`.
3. Inputs: source file digests and paths (`in`), generated inputs by digest (`$OUT_DIR/*`), build-script `rustc-env` values (`env`), dependency outputs (rlib, rmeta and sidecar digests, so a changed dependency body changes the bin key), path-remap policy (`--remap-path-prefix=<ws>=/forge-workspace`).
4. Outputs: each of `rlib`, `rmeta`, executable, **`.forge-lto`** (not reported by rustc), `.d` content, with digest, size and exec bit; `final-link` for whole-program executables; captured `stderr`/`stdout` (diagnostics and artifact notices) replayed on a hit.
5. Link-time environment for a `final-link` unit: linker and driver identity (`clang`, `ld.lld`, `/etc/clang23` configuration), CRT objects, sysroot std rlib set (39 files read), `-C linker`, link arguments. Not recorded in the observed manifest: not run to test whether a linker change misses.
6. What the receipt must **not** need: scheduler knobs (`FORGE_THREADS`, `FORGE_CODEGEN_THREADS`, `FORGE_POWER` all hit), cargo fingerprints and uplifted copies, `.forge-ids` tokens (target-local), temporaries.
7. Verification state: restore digest-checks blobs by default (a flipped byte missed rather than hit in every case); `FORGE_STORE_VERIFY=1` adds quarantine and a message; absent or truncated blobs miss; interrupted restores leave no completed-looking unit.
