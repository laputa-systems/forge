# R2-B agent-lifecycle replay: installed Kache vs plain Cargo (predeclaration)

Status: PREDECLARED before any measured run; results are appended below by a later commit.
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
