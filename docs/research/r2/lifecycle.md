# R2-B agent-lifecycle replay: installed Kache vs plain Cargo (predeclaration)

Status: the predeclaration below was committed before any measured run (66272f70); results follow it.
Host is shared and heavily loaded (load average 40 to 670 on 32 CPUs while preparing). All timings are
"shared host, load L" and descriptive unless the paired ratio is consistent. CPU time (user+sys) is the primary measure.

## Pins
- Kache source for workload 1: 9fdff05299498b03ac3aa608e1f20c5d23a52cb0 (root Cargo.lock sha256 363fefe2...5871b).
- XSH source for workload 2: 72e987fc3f01e9fdc62b629a0389040da5b5db96 (codec lock sha256 0f011275...5838).
- Toolchain: nightly-2026-11-09-x86_64-unknown-linux-musl, rustc 1.102.0-nightly 5b7b37aef, LLVM backend only.
- Installed Kache: 2.0.0-rc.2, ~/.cargo/bin/kache sha256 f13cbb71f625a8b133ad0d66963407892380aa0cf37b0c9c8cae7fe243320981,
  kache-engine sha256 02d2b97e550d8cb6eac47a47f613cfdc11182e2d99f0e6740c60e95246fc36f4,
  .kache-release (release-d7e00e2c13a2da2c6fefe840e493fe32b8521071) sha256 441ea5930595acdf2a8369171c1e54940f9f2ceac2cc028e4af9c85387a6ed32.
- Linker: clang with mold (-B/usr/local/libexec/mold) from the host cargo config, copied into a private CARGO_HOME; identical in every arm.

## Workloads (fixed)
- W1: kache-protocol --lib, target x86_64-unknown-linux-musl, 9 native tests (8 upstream plus the r2_oracle test).
  Command: cargo test --frozen --message-format=json -p kache-protocol --target x86_64-unknown-linux-musl -jN --lib -- --test-threads=1
- W2: xsh-codec (own workspace, own lock; exported scope is .cargo/config.toml plus crates/xsh-codec), same target (not R1's GNU
  target: this host has only the musl std), default features, 14 native tests (13 upstream plus r2_oracle).
  Command: cargo test --frozen --message-format=json --target x86_64-unknown-linux-musl -jN --lib --tests -- --test-threads=1
- Base = pinned export plus an oracle test that reads R2_V / R2_UNIT / R2_LEVEL at run time (research/rust-stack/r2/lifecycle/prep.sh).

## Lifecycle per agent
arrive (cp of the base export into a fresh dir, fresh target) -> first test -> body edit 1 -> test -> body edit 2 -> test ->
body edit 3 -> test -> invalid edit (E0382, expected diagnostic) -> repair -> test -> shared edit -> test -> teardown.
Short-lived agents stop after body edit 1. Edits are unique per agent (value 2000 + 10*agent + k).
Shared edit: W1 kache-core size.rs alias (shared dependency); W2 public const DEFAULT_LEVEL in xsh-codec.
Base kinds: O original; E1 = base + earlier agent's three body edits; E2 = base + a divergent earlier agent's
interface/shared (W1) or public-signature (W2) edit.
12-agent roster, ready order (fixed): a01 O long, a02 E1 long, a03 O short, a04 E2 long, a05 O long, a06 E1 short,
a07 O short, a08 E2 short, a09 O long, a10 E1 long, a11 O short, a12 E2 long (7 long, 5 short).

## Arms
P plain Cargo, dev-default private incremental, RUSTC_WRAPPER empty. K installed Kache as RUSTC_WRAPPER, default adaptive policy,
private cold store (KACHE_CACHE_DIR, KACHE_RUNTIME_DIR, KACHE_SOCKET_PATH under a private path, KACHE_CONFIG private, host config off), its
private daemon started inside the same cpuset. S same but store preseeded by one O-base build (cost counted separately and in totals).
C (restore on arrival, then private incremental): the installed Kache has no incremental_policy switch (source and binary inspected);
adaptive-incremental-v1 is built in and does exactly this, so C is not a distinct arm; S is its realisation.
Remote: unavailable (removed upstream; no remote command in the installed binary).

## Conditions and repeats
(a) single client: agent a01 alone, -j2, taskset 4 CPUs; P/K/S per block, order reversed on even blocks; 10 blocks per workload.
(b) cohort: 12 agents, 4 admitted (xargs -P4), -j1 each, whole cohort including the kache daemon in one 4-CPU cpuset;
P and S alternate order per block; W1 10 blocks, W2 5 blocks (descriptive).
(c) budget sweep, W1 only, same 4 CPUs: -j1 x4 (the first 3 main cohort blocks), -j2 x2, -j4 x1; 3 blocks each (descriptive).
No p90 claim is made.


# Results

All timings are "shared host", load average between ~40 and ~1300 on 32 CPUs while blocks ran (per-block load before/after is in
`data/*/blocks.tsv`), 4 logical CPUs (24-27) per cohort, other agents unpinned. Treat wall times as descriptive; ratios are paired by
block (arm/P in the same block, order reversed on even blocks). CPU = client user+sys from the R1 measure.py harness (run unmodified) plus the
private kache daemon's /proc utime+stime (read at block end) plus the seed build. "S" totals include the seed everywhere unless a column says "excl seed".
Same test names, pass counts and diagnostics in every arm: all 2939 recorded test steps in data/w1 and data/w2 have status good=1 (expected exit,
no failed test, >=9 tests) and the outcome signature (exit/test count/failed count/hash of sorted test names/error code@primary span) is identical across P, K, S,
single and cohort for each agent and step (checked by awk: 0 differing of 60 agent-steps per workload). The invalid step is E0382 at crates/kache-protocol/src/lib.rs:384 (W1)
and src/compression.rs:672 (W2) in every arm.

## Single client (a01 alone, -j2, 10 blocks per workload, P/K/S order reversed on even blocks)
| metric (median over 10 blocks) | W1 P | W1 K cold | W1 S seeded | W2 P | W2 K | W2 S |
| --- | --- | --- | --- | --- | --- | --- |
| first checked result (copy+test), s | 48.6 | 58.6 | 4.5 | 32.2 | 36.7 | 3.0 |
| edit->test p50 (body1-3, repair, shared), s | 2.50 | 2.80 | 2.92 | 1.65 | 1.55 | 1.55 |
| lifecycle wall excl seed, s | 64.4 | 82.9 | 30.9 | 42.3 | 49.9 | 16.0 |
| seed wall / seed CPU, s | - | - | 56 / 59 | - | - | 36 / 63 |
| lifecycles/h incl seed | 56.1 | 43.5 | 41.4 | 85.1 | 72.2 | 68.8 |
| CPU user+sys incl daemon+seed, s | 62.8 | 78.7 | 82.3 | 71.9 | 87.0 | 89.8 |
| CPU client only, s | 62.8 | 76.9 | 21.0 | 71.9 | 82.2 | 21.9 |
| sampled peak RSS of the step's process group, MiB | 802 | 45 | 38 | 624 | 76 | 61 |
| allocated target at teardown (mean), KiB | 72743 | 79697 | 77729 | 197000 | 207499 | 207522 |
| private store at end, MiB | - | 42 | 42 | - | 166 | 166 |

Paired ratios (arm/P, 10 blocks): first S/P 0.102 (0.062-0.136, 10/10 below P) on W1 and 0.093 (10/10) on W2; K/P first 1.26 (0.89-1.53, 2/10 below) and 1.17 (0/10).
CPU incl seed: K/P 1.22 (1.16-1.30, 0/10 below) W1, 1.23 (0/10) W2; S/P 1.28 (1.15-1.37, 0/10) W1, 1.26 (0/10) W2.
Lifecycles/h incl seed: S/P 0.78 W1 (range 0.60-1.24, S below P in 9/10) and 0.80 W2 (0.61-1.01, 9/10). Lifecycle excl seed: S/P 0.49 W1 (0.32-0.57) and 0.39 W2.
Edit->test p50 K/P 1.04 (0.67-1.38, 4/10 below P) and S/P 1.13 (0.79-1.26, 4/10) on W1; 0.97 (7/10) and 0.98 (6/10) on W2: no edit-latency difference is resolved.
Seed break-even: the seed costs 56 s wall and 59 CPU-s (W1); each later arrival saves about 44 s wall and about 39 CPU-s, so two arrivals pay for the seed.
A cold store (K) never beat plain Cargo on a single worktree: it adds wrapper, daemon and store cost (+22% CPU, +26% first-test wall on W1).

## Cohort: 12 ready agents, 4 admitted, -j1, one 4-CPU cpuset including the daemon (P vs S, balanced order)
| metric (median over blocks) | W1 P (n=10) | W1 S (n=10) | W2 P (n=5) | W2 S (n=5) |
| --- | --- | --- | --- | --- |
| makespan excl seed, s | 176.1 | 74.7 | 245.9 | 85.8 |
| seed wall (serial before cohort, -j4), s | - | 19.8 | - | 24.0 |
| lifecycles/h incl seed | 245 | 460 | 176 | 391 |
| per-agent first checked result p50, s | 48.7 | 5.7 | 70.3 | 6.4 |
| edit->test p50, s | 1.83 | 2.14 | 2.75 | 3.02 |
| CPU incl daemon + seed, s | 552 | 229 | 779 | 313 |
| (of which daemon / seed), s | - | 10 / 45 | - | 12 / 67 |
| sampled aggregate RSS of cpuset-pinned processes (max), MiB | 1980 | 1214 | 1397 | 1218 |
| peak allocated targets (P) / targets+store joint (S), MiB | 388 | 444 | 717 | 923 |
| final private store, MiB | - | 60 | - | 244 |

Paired S/P (W1, 10 blocks): makespan excl seed 0.421 (0.366-0.455, 10/10 below P); lifecycles/h incl seed 1.88x (1.74-2.13, S above P 10/10); first 0.118 (10/10); CPU 0.414 (0.380-0.441, 10/10);
edit->test p50 1.16 (0.97-1.48; S below P in 1/10). W2 (5 blocks, descriptive): makespan 0.335 (0.304-0.353, 5/5), lifecycles/h 2.38x, CPU 0.383, first 0.081, edit 1.05 (1/5 below P).
Edit latency is the one place where seeded Kache is not better: about +5% to +16% in the cohort, unresolved on single client.

## Work counts and kache hits/misses by cause (private event log, data/*/events-total.tsv, summed over blocks)
Hits came from the private store: the event log lives in the block's private KACHE_RUNTIME_DIR and the store started empty (S: only the seed block populated it).
- W1 cohort S, per block: 333 local_hit restores (about 1.2 s total restore time, 3.5 ms each), 3 misses in first tests (the E1/E2 changed units), 24 seed compiles, 54 adaptive incremental compiles on edits
  (19 "adaptive seed" and 35 "adaptive active" passthrough compiles; incremental output is not stored), 48 noncompile queries (passthrough not-a-compile).
  Plain Cargo (P) per block: 335 cargo units rebuilt (288 first tests + 47 edits). W2 cohort S per block: 460 hits (about 2.4 s restore), 6 misses plus 2 duplicate-store events, 137 seed compiles (includes C builds), 167 incremental edit compiles; P 568 units rebuilt.
- Single cold K (W1, blocks 5-10 only, see limits): first test 28 misses (24 compiles) per block, edits adaptive seed+active passthrough; S first test: 28 local_hit, 0 compiles.
- Miss causes recorded: miss (no entry), passthrough "adaptive seed" and "adaptive active" (edit rebuilt incrementally), passthrough "unsupported" (build-script probe), "not-a-compile".
- Retention/eviction: entries_evicted 0 in all 61 saved gc_stats records. The stores stayed 42-61 MiB (W1) and 166-244 MiB (W2) against a 91 GiB default limit, so eviction was NOT exercised
  (a small-limit probe was not run). cargo-gc was not engaged (RUSTC_WRAPPER, not the cargo shim); its effect on retained targets is unmeasured.

## Budget sweep (W1, S and P, n=3 blocks each, descriptive; -j1x4 column is the median of the 10 main blocks)
| config at 4 CPUs | P makespan s | P lifecycles/h | S makespan excl seed s | S lifecycles/h incl seed | S edit p50 s |
| --- | --- | --- | --- | --- | --- |
| -j1 x 4 admitted | 176 | 245 | 75 | 460 | 2.14 |
| -j2 x 2 admitted | 241 | 179 | 116 | 316 | 1.89 |
| -j4 x 1 admitted | 416 | 134 | 226 | 169 | 2.24 |
Every individual j2 and j4 block was slower than every j1 block for both arms (3 of 3 each, descriptive). P p50 edit latency barely moves with -j (1.83, 1.95, 2.03 s):
edit rebuilds are one crate and cannot use more cores. So at fixed 4-CPU capacity the sweep supports keeping Cargo -j1 per agent and admitting more agents, not raising job budgets.

## Proposal (not a default change; not qualified by this experiment alone)
1. Retained (long-lived) worktrees: keep a stable per-worktree CARGO_TARGET_DIR (the identity that lets rustc incremental state survive) and plain Cargo incremental. Kache adds nothing for edit latency (+4% to +16% or unresolved) and cost +20% CPU when cold.
2. Ephemeral worktrees (arrival from a base or evolved base): preseed one local Kache store per host from a base build, enable the wrapper with the default adaptive policy, and use a fresh target per worktree. Measured: first checked result 10x to 12x faster, CPU 0.38-0.41x, makespan 0.34-0.42x in the cohort. Only two arrivals are needed to repay the seed in wall and CPU.
3. Escape hatch: RUSTC_WRAPPER empty (or KACHE_DISABLED=1) per worktree to fall back to plain Cargo without touching other agents. The installed Kache has no incremental_policy setting, so there is no per-policy escape short of disabling it.
4. Admission at 4 logical CPUs: Cargo -j1 per agent, 4 admitted; RAM reserve 1 GiB per admitted agent (observed pinned-process RSS 1.2-2.0 GiB for 4 agents on these small crates, step peak up to 0.8 GiB at -j2; heavier crates unmeasured); disk reserve 0.25 GiB per agent target on W2 (0.08 GiB W1) plus the store (0.06-0.25 GiB), and refuse admission below 10 GiB free (also Kache's own recovery floor).
5. Not established: direct LLD (not run), remote store (unavailable), p90 (needs >=30 per stratum; not claimed), Forge backend (not cacheable by Kache today; other lane), retention under a small store limit.
6. C (restore on arrival, then private incremental) is already what the installed adaptive policy does after a preseeded store (S); there is no switch to make a separate arm.

## Limits and noise
- Shared host with load 40-1300; all wall times descriptive. Kache and Cargo ran in the same cpuset in the same block; other agents were not pinned.
- Single-client P/K/S used -j2 (R1 setting); the seed in the cohort used -j4.
- Event-to-step attribution (first vs edit class) was fixed mid-campaign (the per-agent event count originally matched only roots under src); single W1 blocks 1-4 and one arm of block 5 have class "?". Cause totals include them; class-split numbers use blocks 5-10 for single W1 (all later blocks, all W2 blocks and all cohort blocks are exact).
- Peak RSS columns: per-step process-group sample (0.2 s) excludes the daemon; "pinned RSS" sums all processes pinned to exactly the cpuset (cargo, rustc, linker, daemon) every 5 s and may include other pinned tasks.
- Target bytes are du of the agent dir; S targets hardlink or clone store blobs, so targets plus store overstate disk (joint figure uses du -skc dedup, assumed to count each inode once).
- W2 used the musl target (host has no GNU std); R1's GNU numbers are not comparable. Edits are tiny single-token edits; edit latencies of 1.5-3 s are dominated by link and test startup.
- Cohort W2 n=5, sweep n=3: descriptive. Blocks were not run on a quiet host.

## Reproduction
```sh
# sources: git -C kache archive 9fdff052... and git -C xsh archive 72e987fc... into .work/src/{kache,xsh}; cargo fetch --locked in each workspace
# with a private CARGO_HOME (.work/cargo-home/config.toml = host linker config minus the wrapper).
sh research/rust-stack/r2/lifecycle/prep.sh          # base trees + oracles
sh research/rust-stack/r2/lifecycle/run-all.sh       # the predeclared campaign, serial
sh research/rust-stack/r2/lifecycle/summarize.sh w1; sh research/rust-stack/r2/lifecycle/events.sh w1   # also w2
```
Raw records: research/rust-stack/r2/lifecycle/data/{w1,w2}/{steps,blocks,metrics,paired,events-agg,events-total}.tsv. R1's measure.py is used unmodified.
Remote store: unavailable (installed binary help lists no remote command; upstream commit b8505c2b removed it).
