# R2-B2: which Forge reuse mechanisms are safe to eliminate?

Status: sections 1 to 3 were written while the measured runs were in progress (the drivers under `research/rust-stack/r2/forge-lifecycle2/` were fixed and smoke-tested before any recorded run; no recorded result was used to change a protocol). Sections 4 onward are results and are added after the runs. Charters: [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md), [Forge charter](../../charter.md). Context: [R2 steering](../../rust-stack-research.md), the first lifecycle lane [forge-lifecycle.md](forge-lifecycle.md) (10 balanced rotations: store hit 25/25 units in 0.65 s, seed 6.6 s, no reuse 25 s; the first edit with a plain store was 2x slower).

## 1. Questions and owner requirements

1. Is the restored incremental session (`FORGE_STORE_INCREMENTAL=1`) really consumed by rustc on the first edit? If not, what removed the first-edit penalty of the plain store?
2. How do FS (store), FSI (store + incremental), FW (worktree seed) and FP (nothing) behave when the agent's base differs from the seeded store (a previous agent's body edits; a public-API edit in a shared dependency crate)?
3. Do four agents on ONE shared store produce the same outcomes as four separate no-store agents, without corrupting the store?
4. What do `forge store gc --max-size` and `--older-than` evict, in what order, and what do they cost the next agent? How much does `v2/incr` add?
5. Is `forge worktree seed` redundant in every deployment, or only with a populated store? Rule from the owner: do not recommend deleting it unless redundancy holds in every deployment.

## 2. Pins and environment

- kache 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 (`git archive` into `.work/base`, committed to a private throwaway git repo for worktrees); Forge release f69f1891 x86-64 musl (sha256 05e4883e...432be), rustc nightly-2026-11-09 (5b7b37ae), `FORGE_NO_LLVM_FALLBACK=1`, `FORGE_OFFLINE=1`, `RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WRAPPER=` empty, global mold/clang linker config identical in every arm (when `RUSTFLAGS` is set for an arm, `-Clink-arg=-B/usr/local/libexec/mold` is repeated so the link is the same), `CARGO_INCREMENTAL` unset. Command: `forge test --frozen [--no-store] -p kache-protocol --lib --target x86_64-unknown-linux-musl -j2 -- --test-threads=1` (8 tests, 25 units). Host: native Alpine x86-64, 32 CPUs, SHARED (load 55 to 90 during all runs; wall times are noisy, CPU user+sys and work counts are the primary metrics). `/` is ext4: no reflinks, so a store restore is a mix of read-only hardlinks (rlibs) and copies.
- Driver: POSIX sh (`env.sh`, `agent.sh` one lifecycle, `exp1.sh` to `exp5.sh`, `units.sh`, `storeinv.sh`); no Python, R1 drivers not used. The lifecycle driver of the first lane (`../forge-lifecycle/`) was not modified.
- Revisions (branches of a private git repo): `base` = pin; `e1` = base + a previous agent's private body edit in `kache-protocol/src/execution.rs`; `e2c` = base + a new `pub fn` in `kache-core`; `e2f` = base + a new `pub fn` in `kache-format`; `g1..g5` = base + a distinct `pub fn` in kache-core (g1-g3) or kache-format (g4-g5). Seeds, all built at base: `store-base-fs`, `store-base-fsi` (`FORGE_STORE_INCREMENTAL=1`), and a seed checkout built with `--no-store` for FW.
- Arms as in the first lane: FP `--no-store`; FS store; FSI store + `FORGE_STORE_INCREMENTAL=1`; FW `forge worktree seed <seed checkout>` then `--no-store`. Stores are copied per lifecycle (`cp -a` of the pristine seed) so one agent never feeds another, except where a shared store is the thing under test (experiments 3 and 4).
- Agent lifecycle (`agent.sh`): worktree setup (FW seed included), `first` test, cumulative unique private body edits `edit1..3` (each followed by the test), `bad` (E0382, no test must launch), `fix` (restore the revision's `lib.rs`). Rows record wall, user+sys, max RSS of the largest process, 1-minute load, the sorted `test ... ok` checksum, the E0382 span and the `forge: N units from the store, M compiled` line. Per-unit hit/miss comes from the `forge:   hit|miss NAME` lines `FORGE_VERBOSE=1` prints and from `strace -f -e trace=execve` (rustc invocations through the wrapper, and build-script executables).

## 3. Predeclared protocol

| # | Experiment | Design | Reps | Primary metrics |
|---|---|---|---|---|
| 1 | Incremental-session consumption | FP, FS, FSI at base with `RUSTFLAGS=-Ztime-passes` (all arms, stores seeded with the same flag). Steps first, edit1, edit2. Rep 0 under strace (rustc argv: `-C incremental=`, `-Zremap-cwd-prefix`; state of `target/.../incremental` and `.forge-pending/*.ptr` after each step). From the last rustc block of each log: `type_check_crate`, `MIR_checking`, `find_cgu_reuse`, `codegen_*`, `total`. | 8 balanced (arm order rotated and reversed) + 1 traced | edit1 CPU and wall, pass times, pointer consumed or not |
| 2 | Divergent revisions | scenarios e1, e2c, e2f x arms FP FS FSI FW; steps first, edit1, edit2; arm order cyclically shifted per scenario and reversed for rotation > 5; stores copied pristine per lifecycle | rotation 0 traced (units) + up to 10 | hits, compiled units by name, time to first checked result, CPU |
| 3 | Concurrent worktrees | 4 agents (base, e1, e2c, e2f) at once under `taskset -c 24-31`: W = FSI on ONE shared pre-seeded store, C = FSI on ONE shared empty store, P = FP four separate no-store targets; full lifecycle (first, edit1-3, bad, fix); after W/C: `forge store verify`. | >= 5 blocks (variant order rotated) | makespan, summed CPU, per-agent hits, identical outcome per revision across variants, verify result |
| 4 | Retention and GC | Sequence e1 e2c e2f g1 g2 g3 g4 g5 on a store seeded at base for FS and FSI; record bytes, units, incr records and blobs after each agent. Then on copies of the final FSI store: `gc --max-size` at 80, 50, 30, 15 percent of its size and `gc --older-than 2` after aging the units the base seed does not hold to 10 days; evicted units by crate and final-link flag; next agents (base, e2f) 5 reps each per level: hits, time to first result. | 1 sequence, 5 next agents per level | evicted set and order, next-agent hits and time |
| 5 | Deployments for `worktree seed` | (a) no store: FP vs FW; (b) empty store: FS vs FS+seed; (c) populated store: FS vs FS+seed; (d) store link mode `copy` as a proxy for the EXDEV path (a second filesystem cannot be created under the worktree without root; `/dev/shm` and `/tmp` are outside the allowed write area), (e) a non-git export; (f) seed built at another revision; (g) a build script that compiles C (fixture) with and without a seed, store, and native cache; strace for which build scripts run in each arm | descriptive, >= 5 per cell where cheap | build scripts executed, units compiled, first-test CPU and wall |

Equivalence checks: in every experiment the same test names and results (checksum) per revision across arms, and the same E0382 span. Evidence labels: a ratio is called decisive only with >= 10 paired reps and a consistent sign; everything else is descriptive. Disk guard: stop below 10 GiB free; targets deleted at teardown.

## 4. Results

All numbers are from the committed records in [`research/rust-stack/r2/forge-lifecycle2/`](../../../research/rust-stack/r2/forge-lifecycle2/) (`*-steps.tsv` per step, `*-summary.tsv` and `*-units.tsv` derived by the sh/awk scripts there). Host: native Alpine, 32 CPUs, shared with other agents; the 1-minute load before measured steps ranged 21 to 115 (experiment 1: 55 to 89, 2: 23 to 115, 3: 38 to 113, 4: 43 to 91, 5: 40 to 77), so **wall times are descriptive and CPU user+sys and work counts are the primary metrics**. Each experiment ran its arms in rotated order; experiments ran concurrently on disjoint CPU sets (1: 8-15, 2: 16-23, 3: 24-31, 4: 8-15 after 1, 5: 0-7) with separate `FORGE_HOME` directories, so they did not share the scheduler slots. Outcome equivalence held everywhere: every successful test step ran the same 8 tests with the same results (one sorted-line checksum in all arms, scenarios, revisions and variants), and in experiment 3 all 144 `bad` steps exited 101 with `error[E0382]` at `crates/kache-protocol/src/lib.rs:377:5` and no test launch. No step failed unexpectedly (rows: exp1 187, exp2 726, exp3 1152, exp4 398, exp5 215, exp5g 90; the only non-zero exits besides the `bad` steps are the 5 expected non-git seed refusals).

### 4.1 Is the restored incremental session consumed? Yes (10 balanced reps + 1 traced)

Arms FP, FS, FSI at base, `RUSTFLAGS=-Ztime-passes` in all arms (stores seeded with the same flag); steps first, edit1, edit2; medians over 10 reps (`exp1-summary.tsv`, `exp1-passes-summary.tsv`):

| | FP | FS | FSI |
|---|---|---|---|
| first test wall / CPU (s) | 31.1 / 46.4 | 0.57 / 0.64 | 0.55 / 0.62 |
| **edit1 wall / CPU (s)** | 3.00 / 2.95 | **6.06 / 5.92** | 2.97 / 2.88 |
| edit2 wall / CPU (s) | 1.91 / 1.88 | 2.08 / 1.97 | 2.00 / 1.91 |
| edit1 max RSS (MB) | 287 | 307 | 287 |
| edit1 CPU, paired ratio vs FP | | 2.01 (1.82 to 2.08), 0/10 wins | 0.97 (0.82 to 1.08), 7/10 |
| edit1 CPU, paired ratio FSI/FS | | | 0.48 (0.45 to 0.52), 10/10 |
| edit1 wall, paired ratio FSI/FS | | | 0.48 (0.46 to 0.58), 10/10 |

Evidence that rustc loaded the restored session (rustc `-Ztime-passes` blocks of the one crate compiled in edit1, medians of 10, seconds):

| pass | FP | FS | FSI |
|---|---|---|---|
| `type_check_crate` | 0.335 | **1.613** | 0.301 |
| `MIR_checking` | 0.303 | **2.009** | 0.288 |
| `coherence_checking` | 0.089 | 0.259 | 0.082 |
| `find_cgu_reuse` pass present | 10/10 | **0/10** | 10/10 |
| `total` | 2.76 | 5.79 | 2.72 |

State of `target/x86_64-unknown-linux-musl/debug/incremental` (11/11 lifecycles, identical every time): after `first` (25 store hits) FSI holds three `.forge-pending/*.ptr` files (kache_core, kache_format, kache_protocol; each names `k1`, `k2` and `crate-dir`) and no session directory, FS holds nothing, FP holds three real sessions (about 25 MB). After edit1 FSI holds two pointers (the unedited crates stay lazy) and one materialised `kache_protocol-<hash>` session directory of 17.5 MB (the pointer was consumed); FS holds one fresh session directory of 17.6 MB; FP has its three sessions. Traced (`strace -f -e trace=execve`, rep 0): the edit1 rustc of all three arms carries `-C incremental=<target>/.../incremental`; FSI's also carries `-Zremap-cwd-prefix=/forge-workspace`, FS's and FP's do not; FS and FSI `first` run no rustc at all.

**Answer.** With `FORGE_STORE_INCREMENTAL=1` the restored session is consumed on the first edit: the pointer becomes a session directory before rustc runs, the compile's query results are green (type check and MIR checking 5 to 7 times cheaper, `find_cgu_reuse` runs) and FSI's edit1 is indistinguishable from FP's own warm session (CPU ratio 0.97, range crosses 1). Plain FS gives rustc an empty incremental directory in edit1 (the flag is present, the session is not), so the compile is a cold incremental one (no `find_cgu_reuse`, type and MIR checking recomputed, +3.0 CPU s, 2.01x): the penalty the first lane saw and attributed to a dropped flag is an empty session, which FSI removes. Not directly measured: the per-CGU reuse count (the pinned release prints none; `-Zincremental-info` printed only DepGraph statistics, `FORGE_TIME=1` changes the store key and prints no CGU lines); reuse is inferred from the pass profile and the consumed pointer.

### 4.2 Divergent revisions (10 rotations x 3 scenarios x 4 arms = 120 lifecycles, plus 12 traced)

Store/seed built at base. Scenario e1 = base + a previous agent's body edit in kache-protocol; e2c = base + new `pub fn` in kache-core; e2f = base + new `pub fn` in kache-format. Per-unit evidence is the rotation-0 execve trace (`exp2-units.tsv`) and agrees with every rotation's `forge: N units from the store, M compiled` line:

| scenario | FS / FSI units compiled (hit/compiled) | FW rustc units | FP rustc units | build scripts run (FP, FS, FSI / FW) |
|---|---|---|---|---|
| e1 | kache_protocol test harness only (24/1) | kache_core, kache_format, kache_protocol | all 21 crates + 4 build-script builds | 4 / 0 |
| e2c | kache_core, kache_protocol (23/2) | same 3 | same | 4 / 0 |
| e2f | kache_format, kache_protocol (23/2) | same 3 | same | 4 / 0 |

A change in a crate misses that crate and everything that depends on it (kache_format and kache_core are independent of each other: e2c does not miss kache_format); no early cut-off was observable with this graph.

Medians over 10 rotations (wall s / CPU s; `exp2-summary.tsv`, `exp2-summary-vs-FS.tsv`); ttfr = setup + first (includes the FW seed):

| scenario | step | FP | FS | FSI | FW |
|---|---|---|---|---|---|
| e1 | ttfr | 27.1 / 44.5 | 5.4 / 5.5 | 6.4 / 6.2 | 6.7 / 7.3 |
| e1 | edit1 | 1.71 / 1.67 | **5.64 / 5.46** | 1.80 / 1.74 | 1.81 / 1.71 |
| e2c | ttfr | 28.6 / 45.0 | 5.7 / 5.9 | 7.0 / 7.0 | 6.5 / 7.2 |
| e2c | edit1 | 2.69 / 2.69 | **5.47 / 5.38** | 2.50 / 2.56 | 2.62 / 2.62 |
| e2f | ttfr | 28.2 / 44.4 | 5.8 / 5.9 | 7.1 / 7.2 | 6.8 / 7.4 |
| e2f | edit1 | 2.77 / 2.79 | **5.73 / 5.53** | 2.69 / 2.67 | 2.71 / 2.70 |

Paired ratios (10/10 wins unless stated): FS, FSI and FW ttfr CPU against FP 0.12 to 0.17 (ranges 0.11 to 0.20); FSI against FS ttfr CPU 1.13 to 1.17 (FSI loses 10/10, its cold-miss path runs rustc in an isolated incremental directory and stores the session); FSI/FS edit1 CPU 0.32 (e1), 0.49 (e2c), 0.49 (e2f), wins 10/10; FSI vs FP and FW vs FP edit1 and edit2 ratios 0.96 to 1.02 with ranges crossing 1 (not separable). FW against FSI on ttfr CPU 1.0 to 1.2 (the seed costs about as much as a divergent store); edit2 is equal in all arms.

So with a diverged base the store's advantage collapses from 0.02x (exact hit, first lane) to 0.12 to 0.17x of FP and from "10x better than the seed" to "within 0 to 20 percent of the seed" on ttfr; plain FS still pays +3 to +4 CPU s on edit1; FSI and FW tie on ttfr plus first edit (e1: 6.4+1.8 = 8.2 s FSI, 6.7+1.8 = 8.5 s FW, 5.4+5.6 = 11.1 s FS, 27.1+1.7 = 28.8 s FP).

### 4.3 Four concurrent worktrees on one store (10 blocks per variant, 4 agents each, taskset -c 24-31)

Agents on base, e1, e2c, e2f, full lifecycle (first, edit1 to 3, bad, fix), started together. W = FSI, one shared store pre-seeded at base; C = FSI, one shared EMPTY store (CI before restore); P = FP, four separate no-store targets. Medians over 10 blocks (`exp3-summary.tsv`); ratios are per-block paired against P:

| | W (warm shared) | C (cold shared) | P (separate FP) |
|---|---|---|---|
| makespan (s) | 21.8 | 49.3 | 66.8 |
| summed CPU, 4 agents (s) | 60.1 | 107.1 | 234.0 |
| slowest agent ttfr (s) | 9.5 | 38.2 | 55.2 |
| units hit / compiled, 4 first tests | 95 / 5 | 70 / 30 | 100 compiled (4 x 25, no counters) |
| makespan ratio vs P | 0.33 (0.21 to 0.38), 10/10 | 0.75 (0.38 to 1.01), 9/10 | |
| CPU ratio vs P | 0.25 (0.24 to 0.26), 10/10 | 0.46 (0.44 to 0.49), 10/10 | |
| store at end (KiB, median) | 121 996 | 121 980 | |
| `forge store verify` | rc 0, 0 damaged, all 10 | rc 0, 0 damaged, all 10 | |

Outcomes are identical per revision across W, C, P and N (see below) in all steps. Cold shared store: the four agents together compiled exactly the 30 distinct units (base 25 + e1 1 + e2c 2 + e2f 2), not 100, and ended with the same 30-unit store as the warm one (verify clean), so identical concurrent compiles were shared rather than repeated. With `FORGE_SINGLE_FLIGHT=0` (variant N, 3 blocks, paired with C in the same blocks): 72 to 77 units compiled (not 30), summed CPU 199 to 206 s (C: 96 to 106 s), store 130 to 132 MB (C: 122 MB), makespan 41 to 46 s (C: 38 to 46 s), verify still clean. The single-flight effect is therefore a CPU and store-size one; the makespan gain on 8 CPUs was not separable. Inflight and lock waits are not printed by this release at `FORGE_VERBOSE=1`, so waits were not observed directly; the counts are the evidence. The warm store's win here is mostly the base-exact agent (0.9 s), the other three miss 1 to 2 units each (about 7 s).

### 4.4 Retention and GC (one 8-agent sequence per store kind; 5 next agents per level and revision)

Sequence on a store seeded at base: e1, e2c, e2f, g1 to g5 (first test only; `exp4-growth.tsv`, store KiB):

| | seed | after 1 | after 3 | after 5 | after 8 | per divergent agent |
|---|---|---|---|---|---|---|
| FS | 37 640 | 40 016 | 44 184 | 45 396 | 48 424 | +1.35 MB (0.6 to 3.0) |
| FSI | 63 476 | 82 136 | 122 040 | 160 840 | 221 176 | **+19.7 MB** (18.7 to 20.5) |

FSI's `v2/incr` records grow by 2 per agent (3 to 18) and the blobs behind them by 6 to 8 files; the seed store alone is 26 MB (+69 percent) larger. The units directory is the same size in both (344 to 452 KB).

`forge store gc` on copies of the final FSI store (221.1 MB, 40 units, 9 final links, 18 incr records; `exp4-gc-recount.tsv`, `exp4-evicted.tsv`, `exp4-next.tsv`; each gc took 0.04 to 0.07 s):

| level | store after (MB) | units (final links) after | incr records | evicted | next agent base: hit/compiled, wall s | next agent e2f |
|---|---|---|---|---|---|---|
| none | 221.2 | 40 (9) | 18 | nothing | 25/0, 0.56 | 25/0, 0.65 |
| `--max-size` 80 percent (176.9 MB) | 170.0 | 37 (6) | 15 | 3 kache_protocol final links | 24/1, 6.30 | 25/0, 0.53 |
| 50 percent | 105.6 | 33 (2) | 11 | 7 final links | 24/1, 6.27 | 24/1, 6.41 |
| 30 percent | 66.3 | 30 (0) | 8 | 9 final links + 1 kache_core lib | 24/1, 6.33 | 24/1, 6.53 |
| 15 percent | 32.6 | 20 (0) | 2 | 9 final links + 11 libs (kache_core 4, kache_format 3, deser_json, indexmap, proc_macro2, syn) | 19/6, 13.87 | 19/6, 13.53 |
| `--older-than 2` after aging the 15 non-base units to 10 days | 63.4 | 25 (1) | 3 | exactly the 15 non-base units (kache_core 4, kache_format 3, final links 8) | 25/0, 0.44 | 23/2, 7.05 |

Findings: (1) eviction order matches the docs: only final links go first (kache_protocol test harnesses), libraries only after no final link is left, least recently used first among the finals (at 80 percent the base harness, last used at seeding, was evicted and e2f's, used more recently, was kept); (2) the cost of the next agent is a step function, not proportional: one lost final link costs a 6 s compile (0.56 to 6.3 s wall, CPU 0.57 to 6.2 s), eleven lost libraries 14 s / 17.4 CPU s, against 31 s / 46 CPU s with no store; (3) `--older-than` works on the manifest and incr-record times (here set with `touch -t`, which sets both access and modification time; which of the two Forge reads was not separated) and removes the aged units' incr records and blobs with them (`removed 15 units and 56 files (160.9 MB); 25 units left (63.1 MB)`), leaving the base seed and a base agent at 25/0; (4) the in-run unit counts in `exp4-gc.tsv` count the `units_kb` line as a unit and print blanks for zero: use `exp4-gc-recount.tsv`. The first `--older-than` attempt (`touch -d '10 days ago'`, unsupported by busybox) aged nothing and evicted nothing, rows `old2d_unaged` in `exp4-next.tsv`. The background auto-gc (`[store] max_size`) and gc under concurrent builds were not run.

### 4.5 `forge worktree seed` against every deployment (5 reps per cell; `exp5-summary.tsv`, `exp5g-summary.tsv`)

Cell medians for the first test of a fresh agent at base (ttfr = setup + first; CPU s; rustc units are execve-traced crate names compiled; build scripts = executables run). `/` is ext4 without reflinks.

| deployment | cell | ttfr wall / CPU | store hit/compiled | rustc units | build scripts run |
|---|---|---|---|---|---|
| no store | FP | 51.4 / 58.9 | | 21 (all) | 4 |
| no store | FW (seed from a no-store build) | **10.4 / 9.8** | | 3 workspace crates | **0** |
| store empty (CI before restore) | FS | 54.9 / 59.0 | 0/25 | 21 | 4 |
| store empty | FSW (store + seed from a no-store build) | **8.6 / 8.4** | 0/3 | 3 | 0 |
| store empty | FSW, seed built with the store | 9.6 / 8.5 | 0/3 | 3 | 0 |
| store populated | FS | **1.26 / 1.50** | 25/0 | 0 | **4** |
| store populated | FSW, seed built with `--no-store` | 7.9 / **8.25** | 0/3 | 3 | 0 |
| store populated | FSW, seed built WITH the store | **0.98 / 0.99** | 3/0 | 0 | **0** |
| store populated, `FORGE_STORE_LINK_MODE=copy` | FS | 1.27 / 1.51 | 25/0 | 0 | 4 |
| store populated, non-git export | FS | 1.49 / 1.47 | 25/0 | 0 | 4 |
| non-git export | FW | setup exit 1: `forge: worktree seed: <seed> is not a checkout of this repository` (5/5) | | | |
| no store, seed built at another revision (e2f) | FW | 9.7 / 9.5 | | 3 | 0 |

Build-script check: **a store hit does not skip running build scripts.** In FS and FSI first tests with 25 of 25 units from the store the trace shows the four build-script executables (libc, proc-macro2, quote, zmij) run again, as the docs say; a seed skips them (0 runs) because Cargo sees the seeded registry units as fresh. Their cost on this workload is small (about 0.5 CPU s: 1.50 against 0.99 for a store-built seed), so the seed's extra reuse on top of a populated store is real but minor here. A seed built with `--no-store` is harmful together with a populated store: the seeded dependency units carry no store identity, the log says `miss kache_protocol ... a dependency was not built by forge`, the three workspace crates are compiled (8.25 CPU s) instead of restored (1.50). The seed only helps a populated store if its source checkout was itself built with that store.

Heavier build script (fixture `fixture-bsfix`: registry dependency `libsqlite3-sys =0.39.1` with feature `bundled`, compiles the SQLite amalgamation through the `cc` crate; FORGE_HOME either fresh ("cold native cache") or the one that built the seed):

| cell | ttfr wall / CPU | store hit/compiled | rustc units | build script runs | clang execs |
|---|---|---|---|---|---|
| g1 FP | 19.1 / 17.7 | | 8 | 1 | 179 |
| g2 FW (seed built without store) | 1.56 / 1.37 | | 2 (bsfix and libsqlite3_sys, whose lib embeds OUT_DIR so it is never seeded) | 0 | 27 |
| g3 FS populated, cold native cache | 2.12 / 1.71 | 8/0 | 0 | **1** | 11 |
| g4 FS populated, warm native cache | 1.89 / 1.42 | 8/0 | 0 | 1 | 11 |
| g5 FSW populated + store-built seed | 1.31 / 1.03 | 0/1 | 1 | 0 | 4 |

Here too the store re-runs the dependency's build script, which compiles the C (about 0.7 CPU s at `-O0`); the seed skips it; the difference is under 1 CPU s and the cold/warm native cache made no difference at `-O0`. A C-heavy, optimised or genuinely slow build script was not measured and could make the difference larger.

Deployments that could not be tested: **store on a different filesystem (EXDEV)** (no second filesystem can be created under the worktree without root; `/dev/shm` and `/tmp` are outside the permitted write area): `FORGE_STORE_LINK_MODE=copy` was used as a proxy for the copy fallback and costs nothing measurable at 38 MB (1.27 against 1.26 s), but it is not the EXDEV path itself; on this ext4 the seed always copies (no reflinks). A seed from a checkout with a different `Cargo.lock` and an optimised/release profile were not run.

## 5. Which mechanisms are safe to eliminate

Owner rule applied: `forge worktree seed` is not recommended for deletion unless redundant in every deployment. It is not.

| mechanism | verdict | evidence |
|---|---|---|
| `forge worktree seed` | **Keep.** Not redundant in no-store (10.4 against 51.4 s, 4.9x less wall, 6.0x less CPU), empty-store (8.6 against 54.9 s) and diverged-base deployments (within 0 to 20 percent of a store's ttfr); only partly redundant with a populated store (store alone 1.50 CPU s, 4 build scripts run; store plus store-built seed 0.99 CPU s, 0 run) | 4.2, 4.5 |
| seed combined with a store | **Fix or guard, do not rely on it.** A no-store seed makes a populated store lose 25/25 hits (8.25 against 1.50 CPU s). A guard or a warning when the seed source was not built with the same store is the cheap repair | 4.5 |
| plain store without `FORGE_STORE_INCREMENTAL` (FS) | Keep as the default for now. Its only defect (first edit 2.0x CPU) is removed by FSI, but FSI grows the store about 14x faster per divergent agent (+19.7 against +1.35 MB) and adds 1 to 1.3 s to a divergent first test, so FSI is a trade, not a strict improvement | 4.1, 4.2, 4.4 |
| `FORGE_STORE_INCREMENTAL=1` | Keep opt-in. It works as documented (4.1) and is the best store arm once any edit follows (e1: 8.2 s against 11.1 s FS to first edit). Making it the default needs a size policy (gc `--max-size` budget per agent) first | 4.1, 4.2, 4.4 |
| single-flight deduplication | Keep: 30 against 73 to 77 compiles and half the CPU on a cold shared store | 4.3 |

No existing reuse mechanism is shown safe to eliminate. Deployments enumerated: (1) no store (`--no-store`): seed needed; (2) empty or cold store (CI before restore): seed needed, store gives nothing; (3) populated store, exact base: seed redundant except build-script reruns, and harmful if built without the store; (4) populated store, diverged base: seed within 0 to 20 percent of store; (5) non-git export: seed impossible, store works; (6) seed source at a different revision: seed still delivers its registry dependencies (9.7 s); (7) store on another filesystem (EXDEV): not testable here, copy mode used as a proxy; (8) gc'd store: the store's value degrades stepwise (4.4) and the seed does not.

## 6. Limits and what was not run

One workload (kache-protocol lib tests, 25 units, 4 build scripts, debug test profile), one revision pair family (additive `pub fn` edits and a private body edit), x86-64 musl on ext4 without reflinks, Forge release f69f1891, 10 paired reps for decisive comparisons except where stated (experiment 4 and 5 cells are 5 reps, descriptive; the divergent seeds were built once). Wall times carry load 21 to 115. Not run: ARM64, release profile, macOS/APFS clonefile, a real cross-filesystem store (EXDEV), a lockfile that differs between seed and agent, background auto-gc and `[store] max_size`, gc during a concurrent build, a store with S3, store sharing between different Cargo features, direct observation of inflight waits, per-CGU reuse counts. The FSW arm (store + seed) is new in this lane; `FORGE_TIME` changes the store key and was not used for timing.

Deviations from the predeclared protocol (all added after seeing a result, none removed): experiment 1 ran 10 reps instead of 8 after the 8-rep result so the comparison is decisive; experiment 3 got 4 more blocks (10) and the N variant (single flight off) to see the effect of the deduplication; experiment 4's `--older-than` row was rerun (`exp4b.sh`) because busybox `touch -d '10 days ago'` aged nothing; experiment 5 gained the FSW arm with a store-built seed (`exp5b.sh`, because the first FSW result showed a no-store seed breaks store hits) and the fixture `exp5g.sh` (the kache workload's build scripts are cheap). The `-Zincremental-info` and `FORGE_TIME` routes tried first for experiment 1 were abandoned (section 4.1).

## 7. Reproduction and cleanup

`WT` = this worktree. `git archive 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 | tar -x -C .work/base`; `.work/gitrepo` = git init of the export with branches base, e1, e2c, e2f, g1 to g5 (changes described in section 2); seeds built with the drivers (`env.sh WT FS|FSI <store>` once at base with `FORGE_VERBOSE=1`; seed checkout with `FP`; experiment 1 stores with `EXTRA_RUSTFLAGS=-Ztime-passes`). Then `exp1.sh WT 0 10`, `exp2.sh WT 0 10`, `exp3.sh WT 0 9` and `VARIANTS="N C" exp3.sh WT 10 12`, `exp4.sh WT 5` followed by `exp4b.sh WT 5` (the `--older-than` rerun) and `exp4-recount.sh WT`, `exp5.sh WT 5`, `exp5b.sh WT 5`, `exp5g.sh WT 5`; summaries `pairs.sh`, `passes.sh`, `exp3-summary.sh`, `exp4-next.sh`, `cells.sh`, `exp2-units.sh`. All are POSIX sh with awk; no Python; no R1 driver reused; no new dependency. Scripts that were edited while experiments ran (`exp3.sh`, `agent.sh` to `agent5.sh` copies) were edited only between runs. Targets, stores, seeds, worktrees and logs under `.work/` were deleted after the records were taken; peak scratch use was below 2 GiB; no process started by this lane survives (checked with `ps`). The two kache-engine daemons and `/opt/forge` processes visible on the host belong to other agents and were not touched.
