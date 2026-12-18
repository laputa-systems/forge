# R2-C: strict native Forge differential, x86-64 musl pilot

Status: **pilot only**. The required XSH CI gate is native **ARM64** and it is **pending** (not run, no ARM64 host here, no emulation used). Nothing below qualifies ARM64, a Forge release, or a consumer pin.

Scope run: Kache `kache-protocol` lib tests (Forge vs LLVM, strict, same host). Scope not run: the XSH build-once/sharded suite (blocker in section 6).

## 1. Pins and environment

Raw records: [`environment.txt`](../../../research/rust-stack/r2/forge-native/environment.txt) (rustc -vV, forge versions, ldd, doctor), drivers and TSVs in [`research/rust-stack/r2/forge-native/`](../../../research/rust-stack/r2/forge-native/).

| Item | Value |
|---|---|
| Host | native Alpine Linux x86-64, musl 1.2.6, 32 logical CPUs, **shared** (load 17 to 370 during runs) |
| rustc | 1.102.0-nightly, commit 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494, host x86_64-unknown-linux-musl, LLVM 23.1.5 (nightly-2026-11-09) |
| Forge | release-f69f189183dca49437143aad9144c8ffb0cbc62e x86-64 musl archive, sha256 05e4883e...432be (verified by coordinator); `forge v0.2.0 (dev channel)`; read-only extraction |
| Plugin | `librustc_codegen_forge.so` sha256 `71afc2dd638ae491c1cc6aaa6ef9d354d644f49ec2e9fed304f94fbd4c41ddfa` (matches the required value) |
| Plugin ldd | NEEDED `librustc_driver-640d82e8b6e1301c.so`, `libgcc_s.so.1`, `libc.musl-x86_64.so.1`. Standalone `ldd` cannot resolve librustc_driver (it is provided by the rustc that loads the plugin); `forge doctor` reports `pass host ... rustc loads librustc_codegen_forge.so` |
| forge doctor | exit 0, "Forge works (3 warnings)": no `forge` on PATH; project toolchain file wants a different nightly (irrelevant, run from the Kache export); plugin "has no marker". Cargo used by Forge: FORGE_CARGO = same nightly cargo 1.102.0-nightly (c07ac2c4d 2026-11-06) |
| Explicit env | FORGE_RUSTC, FORGE_CARGO, FORGE_BACKEND set to the checked tools; FORGE_HOME, FORGE_STORE private under the worktree; FORGE_NO_LLVM_FALLBACK=1; RUSTC_WRAPPER= and CARGO_BUILD_RUSTC_WRAPPER= (no kache, no store); CARGO_INCREMENTAL=0; invoked by absolute toolchain path (not the kache cargo shim) |
| Linker | identical both arms, from the host `~/.cargo/config.toml`: musl linker `clang` with `-Clink-arg=-B/usr/local/libexec/mold` (the config's `-C linker=clang` and strip=symbols appear in every rustc line of both arms). The pinned XSH static-CRT flags were not applied: this pilot is the Kache scope, not the XSH image |
| Source | kache 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 exported with `git archive`; one `cargo fetch --locked` prefetch, all runs `--frozen` |
| Driver | POSIX sh only (`env.sh`, `controls.sh`, `timing.sh`); no Python, R1 drivers not used |

## 2. Commands

LLVM arm: `cargo test --frozen -p kache-protocol --lib --target x86_64-unknown-linux-musl -j2 -- --test-threads=1`

Forge arm: `forge test --frozen --no-store --no-llvm-fallback --no-host-macros -p kache-protocol --lib --target x86_64-unknown-linux-musl -j2 -- --test-threads=1`

Flag spellings were checked against the pinned binary's `forge help` (not only the repository docs, which are at a later source commit). Independent fresh targets per arm.

| Run | Exit |
|---|---|
| LLVM cold | 0, 8 passed / 0 failed / 0 ignored |
| Forge cold | 0, 8 passed / 0 failed / 0 ignored |

Same 8 test names and results in both arms (sorted lists identical; see `.tests` equality below).

Note: Forge adds `-Zthreads=4` ("2 jobs, 4 front-end thread(s)") to every unit by default; the LLVM arm has no `-Zthreads`. This is Forge's default product behaviour and is **not** equalised; it is a difference in what is being compared.

## 3. Backend audit (every rustc exec captured with `strace -f -e trace=execve`)

Full table: [`backend-audit.tsv`](../../../research/rust-stack/r2/forge-native/backend-audit.tsv). The audit is the exec arguments of the real rustc children (`-Zcodegen-backend=...librustc_codegen_forge.so` present or absent), because `cargo -vv` hides the flag (the wrapper adds it) and `FORGE_VERBOSE=1` printed no per-unit lines under `--no-store`.

| Role | Backend | Units |
|---|---|---|
| target (`--target` given), incl. the test unit `kache_protocol` | Forge | 15 of 15 |
| host build scripts (`build_script_build`) | **Forge** | 4 |
| host libraries (unicode_ident, proc_macro2, quote, syn) | **Forge** | 4 |
| host proc-macro (`deser_derive`) | **LLVM** | 1 (the only declared host-helper exception) |

Findings: (a) every target-role unit is Forge-compiled, no LLVM fallback; (b) despite `--no-host-macros`, host build scripts and host rlibs were Forge-compiled on this pin and the build scripts ran successfully; only the proc-macro dylib went to LLVM. The R1 recipe's expectation that build scripts use an "explicitly named LLVM host path" does not hold here. Those host units are therefore Forge evidence as well as being dependencies of target code, but this is one small graph. (c) `forge timings` (separate cold `build` run, no store) labels one `proc_macro2` unit "llvm" (171 ms) beside the Forge one; my execve capture of the test graph shows a single Forge `proc_macro2`. I did not resolve the difference (different command, unit graph).

Test executable (readelf/file), both arms: ELF 64-bit PIE, x86-64, **static-pie**, no ELF interpreter, stripped. Sizes: LLVM 2,696,984 B, Forge 2,419,032 B. `.comment` identical in both (rustc version, "Linker: LLD 23.1.3", GCC 9.4.0): the linker path is the same.

### 3a. Re-check of `--no-host-macros` (follow-up, execve argv, three configurations)

Raw: [`host-macros-audit.tsv`](../../../research/rust-stack/r2/forge-native/host-macros-audit.tsv); driver `hostaudit.sh`. Fresh cold `forge test --no-run` per configuration: (flag) `--no-host-macros`; (default) neither flag nor env; (envzero) `FORGE_HOST_MACROS=0` only. All three exit 0 and give the **identical** per-unit result: 4 build scripts, `unicode_ident`, `proc_macro2`, `quote`, `syn` (host role, no `--target`) carry `-Zcodegen-backend=<forge>/lib/librustc_codegen_forge.so`; only the `deser_derive` proc-macro has none (LLVM). Neither the flag nor the env var changes anything on this host.

Exact decisive argv fragments (flag config; paths and --extern/--check-cfg elided):

- build script: `rustc --crate-name build_script_build --edition=2021 ... --crate-type bin --emit=dep-info,link -C embed-bitcode=no ... -C linker=clang -C strip=symbols --cap-lints allow ... -Zcodegen-backend=<forge>/lib/librustc_codegen_forge.so`
- host rlib: `rustc --crate-name proc_macro2 --edition=2021 ... --crate-type lib --emit=dep-info,metadata,link -Z embed-metadata=no -C embed-bitcode=no ... -C linker=clang -C strip=symbols --cap-lints allow ... -Zthreads=4 -Zcodegen-backend=<forge>/lib/librustc_codegen_forge.so`

Pinned binary's own `forge help` says: "--no-host-macros  compile proc-macros and host libraries with LLVM (also FORGE_HOST_MACROS=0). By default Forge compiles them too on macOS and Linux glibc hosts, and one that rustc cannot load, or that crashes it, goes back to LLVM by itself". Verdict: for **host libraries** (proc_macro2, quote, syn, unicode_ident) the observation **contradicts** that text on this musl host, with or without the flag. Proc-macros match it (LLVM in all three configs, so the musl default already behaves as the flag). The help text does not mention build scripts, and the CLI docs exempt build scripts and proc-macros from `--no-llvm-fallback`; build scripts being Forge-compiled is therefore unspecified rather than contradicted. Not diagnosed further (no source reading of the pinned release).

## 4. Edit and input controls (both arms, same sources, [`controls.tsv`](../../../research/rust-stack/r2/forge-native/controls.tsv))

Both arms ran every step from warm targets, each step's sources applied once and run by LLVM then Forge. Steps are rebuilds of `kache-protocol` only (one `Compiling` line each arm).

| Control | LLVM rc / tests | Forge rc / tests | Match |
|---|---|---|---|
| c0 restore/touch rebuild | 0, 8 ok | 0, 8 ok | yes |
| c1 private body edit (`compatible` operand order) | 0, 8 ok | 0, 8 ok | yes |
| c2 public signature edit + caller (`compatible(floor)`) | 0, 8 ok | 0, 8 ok | yes |
| c3 feature on (`--features test-support`) | 0, 8 ok | 0, 8 ok | yes |
| c3b feature off | 0, 8 ok | 0, 8 ok | yes |
| c4a added build.rs + generated const + test | 0, 9 ok | 0, 9 ok | yes |
| c4b declared env input `KACHE_R2_GEN=47` (rerun-if-env-changed) | 0, 9 ok | 0, 9 ok | yes |
| c4c env input unset | 0, 9 ok | 0, 9 ok | yes |
| c5 invalid edit (use after move) | 101, **E0382** at `crates/kache-protocol/src/lib.rs:377:5`, no test launch | 101, **E0382** same span, no test launch | yes; diagnostic text (first 12 lines) identical |
| c6 repair | 0, 8 ok | 0, 8 ok | yes |

Test count: R1 reported nine kache-protocol tests, this export runs eight. R1's drivers (`research/rust-stack/r1/cache-generated.py`, `kache-pass-probe.py`) assert "9 passed" because they inject a generated-input fixture (`build.rs` plus a tracked source file) into kache-protocol, adding one test; the unmodified 9fdff052 export has 8, and my c4a control reproduces 9 by adding one analogous test. I did not diff R1's fixture against mine beyond that.

Test-name lists were identical per step (per-step sorted `ok` lists diffed equal). The c4 test compares the compiled constant to the runtime env, so a stale build script output would fail; c4b/c4c passing in both arms shows the generated input was re-derived. Limits: one crate, small edits, no release profile, no proc-macro/dependency edit, no generic cross-crate inlining.

## 5. Timing (shared host: descriptive; load stated)

Raw: `timing-cold.tsv`, `timing-pairs.tsv`. Host load average was 95 to 236 at cold starts and 313 to 372 for the pairs: **not a quiet host**, CPU contention can dominate. Cold runs were not pinned. Pair runs were pinned to the same CPU set (`taskset -c 8-15`) per the coordinator note, but other agents' load still hit those cores.

Cold (prefetched, empty target, stores off, incremental off; ABBA/BAAB order, n=4 per arm, all exit 0, 8 tests):

| | LLVM | Forge |
|---|---|---|
| wall s (4 runs) | 30.95, 30.59, 35.41, 33.06 (median 32.0) | 35.59, 31.62, 33.24, 34.90 (median 34.1) |
| CPU user+sys s | 47.8, 49.2, 50.1, 49.6 (median 49.4) | 45.8, 44.1, 44.7, 45.0 (median 44.9) |
| peak RSS (largest process) | 462 MB | 457 MB |

Descriptive only (n<10, load 95 to 236). Wall not distinguishable (ranges overlap); Forge CPU about 9% lower on every run.

**Frontend-thread confound (follow-up).** Forge adds `-Zthreads=4` only to units with at least 150 kB of `.rs` source (docs/cli.md), the LLVM arm has none. execve capture of the cold Forge test graph shows `-Zthreads=4` on deser_core, proc_macro2, syn, deser_derive, hashbrown, indexmap, libc, deser_json and **no** `-Zthreads` on `kache_protocol` (68 KB of source). So the cold timings above are affected by the mismatch (large dependencies), but the warm edit, which recompiles only `kache_protocol`, ran that unit at one frontend thread in both arms already. The matched variant below still forces 4 threads in both arms for the timed unit.

Warm unique body edit then test, **flags as first run (Forge default, LLVM none; the timed unit is single-threaded in both, so only nominally confounded)** (10 balanced AB/BA pairs, unique `r2_probe` literal per pair, incremental off, stores off, same edit applied to both arms before each run):

| Metric | LLVM median | Forge median | Forge/LLVM paired ratio (median, range) | Forge wins |
|---|---|---|---|---|
| wall s | 5.62 | 5.17 | 0.897 (0.791 to 0.970) | 10/10 |
| CPU user+sys s | 5.28 | 4.74 | 0.892 (0.854 to 0.984) | 10/10 |
| peak RSS | 310 MB | 296 MB | | |

**Matched at 4 frontend threads** (`timing-pairs-matched.tsv`): LLVM arm `RUSTFLAGS="-Clink-arg=-B/usr/local/libexec/mold -Zthreads=4"` (RUSTFLAGS replaces the config's target rustflags, so the mold arg is restated), Forge arm `FORGE_THREADS=4`. execve of one warm edit per arm (`matchwarm.sh`): the `kache_protocol` rustc lines carry exactly `-C embed-bitcode=no -C linker=clang -C strip=symbols -Clink-arg=-B/usr/local/libexec/mold -Zthreads=4` in both arms, Forge additionally `-Zcodegen-backend`; `-Zthreads=4` appears once in each (no duplicate). All 20 runs exit 0, 8 tests.

| Metric | LLVM median | Forge median | Forge/LLVM paired ratio (median, range) | Forge wins |
|---|---|---|---|---|
| wall s | 6.30 | 5.96 | 0.945 (0.707 to 1.100) | 8/10 |
| CPU user+sys s | 5.77 | 5.37 | 0.932 (0.840 to 0.986) | 10/10 |
| peak RSS | 316 MB | 304 MB | 0.959 (0.955 to 0.969) | 10/10 |

Load during the matched pairs was 484 to 659 (the first set: 313 to 372), pinned to the same CPUs 8-15. The matched wall effect is small and not separated from noise (range crosses 1.0); the CPU advantage of about 7% is consistent in 10/10. Read the two tables as: no regression, and a small CPU saving that survives frontend-thread matching; wall is within noise on this host.

Interpretation, bounded: on a shared host at load about 340, Forge was ahead in all 10 pairs by 3 to 21% (wall) and 2 to 15% (CPU), but absolute times of about 5 s include cargo workspace resolution and a one-crate test compile + link plus test run; the per-phase breakdown was not separated for the LLVM arm. Treat as "no regression and a plausible small win on this scope", not a rate. Sub-10% effects are within the load noise.

Forge per-phase timing (`forge timings`, one cold `build -p kache-protocol --target ...`, 8 CPUs pinned, exit 0): 39.5 s wall, 16 rustc invocations, 0 store hits, summed phases frontend 42.5 s, backend 6.4 s (opt 0.22 s, codegen 6.05 s), link 0.98 s, critical path build_script_build -> proc_macro2 -> quote -> syn -> deser_derive -> kache_format -> kache_protocol. Frontend dominates; the LLVM arm has no equivalent breakdown here.

## 6. XSH at 72e987fc: not run (blocker)

Inspected `dev/codegen.xsh`, `dev/ci_container.xsh`, `.github/workflows/ci.yml`.

- CI builds and tests via `dev/ci_container.xsh test`, which builds an argv `docker run --rm --init --privileged --platform ... -v root:/work -v forge:/opt/forge-install:ro -v python -v xsh -v store:/forge-store -e XSH_CODEGEN=forge -e XSH_FORGE=/opt/forge/bin/forge -e FORGE_BACKEND=... -e CARGO_INCREMENTAL=0 -e CARGO_BUILD_TARGET=<triple> -e CARGO_TARGET_<TRIPLE>_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol" -e DIST_PROFILE=verification -e HOST_UID=1000 -e XSH_CI_TEST_PART -e XSH_CI_SHARD <pinned image> /opt/xsh/xsh dev/ci_container.xsh -- --test-container`; inside, `xsh dev/main.xsh -- internal test-linux-ci`. Workflow: a build job per part packs `target`, then rust shards 1..3/3 and native shards 1..3/3 consume it, then `test-gate` verifies each test ran once. An x86-64 pilot job exists (`XSH_CI_TARGET=x86_64-unknown-linux-musl`).
- **Blocker 1**: the test suite requires `docker run --privileged` and the pinned OCI image (index dab9277c...), as root-then-user-1000 with a root-owned Forge copy. Docker/ctrs are forbidden for this lane, so the identical harness cannot be run.
- **Blocker 2**: `dev/gate_lane.xsh` lists many native tests (unshare, mount, chown, mountpoint, namespaces) that need privileged capability; running `internal test-linux-ci` directly on this host would drop the image, capabilities and user mapping, i.e. weaken the suite. Not attempted.
- LLVM control: `dev/codegen.xsh` honors `XSH_CODEGEN=llvm` (steps stay `cargo`), so a private invocation with `-e XSH_CODEGEN=llvm` and everything else identical is the control; the harness overwrites a host-exported value, so it must be set in the docker argv.
- Disk was not the limit (about 32 GiB free at the end).

Minimal handoff for an admitted host with docker and caps (x86-64 pilot, and ARM64 for the required gate): run from an XSH checkout at 72e987fc with the buildlib forge tool (this archive) and python installed, `FORGE_STORE` private:
1. `XSH_CI_TARGET=x86_64-unknown-linux-musl XSH_CI_TEST_PART=rust XSH_CI_SHARD=1/3 dev/bootstrap/xsh-run x86_64-unknown-linux-musl dev/bootstrap/xsh-runtime.lock dev/ci_container.xsh -- test` (repeat for each part/shard, build-once order as in ci.yml), Forge arm with FORGE_NO_LLVM_FALLBACK=1 in the container env.
2. The same with the docker argv's `XSH_CODEGEN=forge` replaced by `XSH_CODEGEN=llvm` (private lab copy of the host half only).
3. Record denominators from `.work/test-records`, wall/CPU, `--no-store` equivalent, and the backend audit as in section 3. The Forge arm should be rerun fresh (own target) after the LLVM arm; each needs at least 13 GiB headroom.

## 7. What this pilot does and does not qualify

Qualifies (finite, x86-64 musl, this pin): Forge f69f1891 loads and compiles all 15 target-role units of the kache-protocol test graph with no LLVM fallback on a rustc-matched native musl host; test executables are static-pie; identical outcomes to LLVM on 10 edit/input controls, including an E0382 refusal with matching class and primary span and no test launch; descriptive timings show no Forge regression.

Does not qualify: ARM64 (the required CI gate) **pending**; the XSH suite (not run); release/optimized profiles; the XSH static-CRT flags; store/warm-reuse behaviour (stores off by design); incremental builds; any consumer pin or release decision; quiet-host timing. Observations to hand to Forge owners: `--no-host-macros` still compiled host build scripts and host rlibs with Forge on this release; Forge's default `-Zthreads=4` differs from the LLVM arm; `FORGE_VERBOSE=1` gives no per-unit backend lines under `--no-store`.

## 8. Cleanup

Arm targets deleted after measurement (about 42 MB each; peak scratch well under 1 GiB). No kache, forge or toolchain process started by this lane survives.
