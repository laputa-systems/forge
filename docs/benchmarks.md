# Benchmarks

The headline numbers below were published by the upstream project. The detailed tables after them come from measurements recorded in this repository, with the scripts that reproduce them.

## Method

- **Machine:** Apple M4 Pro (14 cores) for the headline results and the detailed measurements. Two sections measure the `v0.2.0` release candidate (`79eb21bc`) and state their own method: [Apple M4 Pro](#apple-m4-pro-v020-release-candidate) and [Linux x86-64](#linux-x86-64-amd-ryzen-7-pro-8700ge-zen-4-16-threads) on an AMD Ryzen 7 PRO 8700GE.
- **Toolchain:** `nightly-2026-11-13` (`rustc 1.102.0-nightly (8eb778d04 2026-11-12)`). Its LLVM is **23.1.5**, so "LLVM" below means the same rustc with its default backend.
- **Runs:** interleaved (Cargo, then Forge, then Cargo, and so on), so machine load affects both sides equally. The headline numbers are medians. The in-repo tables give the minimum of N runs, as noted.
- **Workloads:**
  - `synbench` ([`bench/compile/synbench`](../bench/compile)): `syn` parsing and printing Rust sources.
  - `realworld` ([`bench/realworld`](../bench/realworld)): a `regex` + `serde_json` program.
  - The single-file programs in [`bench/programs`](../bench/programs).
- **Correctness:** every benchmark program prints the same output with both backends.

## Headline results (Apple M4 Pro)

### Build times: Cargo vs MBX vs Forge

MBX 1.32 is a build cache for Cargo/LLVM outputs.

| Scenario | Cargo | MBX 1.32 | **Forge** |
|---|---:|---:|---:|
| 2nd git worktree, `synbench` | 7.11 s | 0.44 s | **0.17 s** (0 units rebuilt) |
| Cold build CPU, `synbench` | 15.4 s (7.43 s wall) | 14.9 s (5.07 s wall) | **4.92 s** (4.13 s wall) |
| Warm 1-line edit, `realworld` | 0.55 s | 0.54 s | **0.25 s** |
| No-op rebuild, `realworld` | 103 ms | 61 ms | **34 ms** |

Forge is 42× faster than Cargo and 2.6× faster than MBX on the second worktree. It uses 3.1× less CPU on a cold build, and warm edits are 2.2× faster.

### Binary size vs LLVM 23.1.5

| Binary | LLVM 23.1.5 | **Forge** | Change |
|---|---:|---:|---:|
| `realworld`, macOS | 2.07 MB | **1.64 MB** | **−20.8%** |

### Run time vs LLVM 23.1.5

| Program | Forge run time (LLVM = 100%) |
|---|---:|
| `hashmap` | **72%** (−28%) |
| `synbench` | **75%** (−25%) |
| `realworld` | **79%** (−21%) |

### `rustc`, compiled by Forge

Forge has compiled `rustc` itself:

| | LLVM | **Forge** |
|---|---:|---:|
| Build and link | — | **72 s** |
| Binary size | 232 MB | **89 MB** (−61%) |
| `libLLVM` linked | yes | **0 MB** |
| Startup | 22 ms | **10 ms** |

## Detailed measurements (Apple M4 Pro)

These tables come from the [engineering notes](engineering-notes.md), which have the full context. Each was measured on its own date, so results move between tables as the backend improves.

### `forge` vs `cargo` (`bench/forge_cargo.xsh`)

Minimum of 5 interleaved runs on a busy machine (load average about 30, so expect ±10%). `cargo` means `cargo +nightly build --release`. CPU is user + sys time of Cargo and every rustc.

| `--release` build | cargo: wall / CPU | forge: wall / CPU | forge vs cargo |
|---|---:|---:|---:|
| `synbench`, cold, empty store | 3.94 s / 13.49 s | 1.83 s / 4.59 s | **2.15× / 2.94×** |
| `realworld`, cold, empty store | 3.03 s / 19.85 s | 1.95 s / 12.46 s | **1.55× / 1.59×** |
| `realworld` copied to another directory | 3.03 s / 20.20 s | 0.39 s / 0.71 s | **7.8× / 28×** |

Disk use for `realworld` built in 6 directories:

| | cargo | forge |
|---|---:|---:|
| 6 `target/` directories | 226.8 MB | 5.6 MB (0.93 MB each) |
| Store | — | 39.9 MB |
| **Total** | **226.8 MB** | **45.5 MB (5.0× less)** |

### Compile time vs LLVM (CPU time)

| What | LLVM | Forge | Speedup |
|---|---:|---:|---:|
| `regex-automata` crate, -O0 (rustc CPU) | 1.99 s | 1.16 s | **1.7×** |
| `regex-automata` crate, -O3 (rustc CPU) | 8.63 s | 1.93 s | **4.5×** |
| `syn` + deps, release (CPU / wall) | 15.3 s / 12.3–13.0 s | 4.0 s / 5.7–5.9 s | **3.8× / 2.1–2.3×** |
| `regex` + `serde_json`, release (CPU / wall) | 23.2 s / 8.7 s | 11.8 s / 6.4 s | 2.0× / 1.3× |

All numbers include rustc's own frontend (parsing, type checking, borrow checking), which costs the same with both backends. Forge's code generation alone is about 5× faster than LLVM's, so a Forge release build costs about as much as an LLVM debug build.

### Run time on single-file programs

The current table for the 13 programs in `bench/programs` is in [Apple M4 Pro (`v0.2.0` release candidate)](#apple-m4-pro-v020-release-candidate). Results depend on the workload. On `syn` (parsing 11 MB of Rust), an earlier measurement series had Forge executing 15% fewer instructions than LLVM, at 0.89–0.92× LLVM's cycles. The [engineering notes](engineering-notes.md#runtime-on-real-crates--o3) trace each change.

### Linux containers on the M4 Pro

From containers on the same M4 Pro, minimum of 7 interleaved runs:

- **aarch64 Linux:** the ten benchmarks run at 0.97× LLVM's time (geometric mean). `syn` runs 1.14× faster and compiles with 3.5× less CPU.
- **x86-64 Linux** (emulated, so indicative only): `syn` compiles with 3.3× less CPU and runs 1.10× faster.

## Apple M4 Pro (`v0.2.0` release candidate)

Measured on **2026-12-11** on the `v0.2.0` release candidate (`main` at `79eb21bc`, #1150), built with `cargo build --workspace --release --locked` and installed with `forge setup --backend`.

- **Machine:** Apple M4 Pro (10 performance and 4 efficiency cores, 48 GB), macOS 27.2.1, on AC power. Native `aarch64-apple-darwin` only.
- **Toolchain:** `nightly-2026-11-13` (`rustc 1.102.0-nightly (8eb778d04 2026-11-12)`, LLVM 23.1.5).
- **Runs:** interleaved between the two sides, rotating which side goes first each round. The machine had background load (load average 5–13), which moves a single round by up to ±5%, so the ratios come from several rounds, and the cases near 1.00× were rerun with 21 paired rounds.
- **Correctness:** every program prints the same output, and every kernel the same checksum, with both backends.

### Run time on single-file programs

The 13 programs in [`bench/programs`](../bench/programs), compiled with `rustc -Copt-level=3 -Cpanic=abort -Cdebuginfo=0` (5 interleaved compiles per backend), then run 11 times interleaved, in 3 independent rounds. Median wall time (median of the 3 round medians):

| Program | LLVM | Forge | Forge / LLVM |
|---|---:|---:|---:|
| `hashmap` | 128.62 ms | 105.50 ms | 0.82× |
| `binary_trees` | 1148.73 ms | 991.78 ms | 0.86× |
| `fannkuch` | 149.40 ms | 133.66 ms | 0.89× |
| `sort` | 268.49 ms | 249.37 ms | 0.93× |
| `nbody` | 113.10 ms | 108.21 ms | 0.96× |
| `strings` | 63.62 ms | 61.85 ms | 0.97× |
| `matmul` | 69.84 ms | 68.82 ms | 0.99× |
| `dyn_dispatch` | 281.45 ms | 278.69 ms | 0.99× |
| `mandelbrot` | 529.83 ms | 526.78 ms | 0.99× |
| `sieve` | 123.66 ms | 122.94 ms | 0.99× |
| `spectral_norm` | 102.60 ms | 103.22 ms | 1.01× |
| `push_bytes` | 311.57 ms | 315.32 ms | 1.01× |
| `threaded_interp` | 40.95 ms | 41.61 ms | 1.02× |
| **geometric mean** | | | **0.955×** |

Compiling each file took LLVM 1.41× as long as Forge in wall time and 1.31× the CPU time (geometric means).

`spectral_norm` is the one program slower than with LLVM beyond the noise (1.006–1.014× across reruns). Over 21 paired rounds, `push_bytes` measures 1.002× and `threaded_interp` 0.987×. `sieve` is memory-bound and moves between 0.976× and 1.025× from one rerun to the next.

### Crypto, hash and auto-vectorization kernels

The 20 kernels of the [Linux x86-64 table](#linux-x86-64-amd-ryzen-7-pro-8700ge-zen-4-16-threads) below. `cargo build --release` vs `forge build --release --no-store`; 2 rounds of 7 interleaved process runs × 7 in-process repetitions, median of medians; borderline kernels rerun with 21 paired rounds. Checksums identical with both backends in every run.

| Kernel | Forge / LLVM | 21 paired rounds |
|---|---:|---:|
| `xxh3_64` | 0.94× | — |
| `xxh3_128` | 0.94× | — |
| `sha512` | 0.95× | — |
| `sha256` | 0.96× | — |
| `crc32` | 0.97× | 0.976× |
| `ahash` | 0.98× | 0.983× |
| `av_min_u32` | 0.98× | 0.983× |
| `av_max_u32` | 0.98× | 0.982× |
| `av_for_sum_u32` | 0.99× | 0.997× |
| `av_fold_u32` | 1.00× | 0.998× |
| `av_sum_u8_widen_u32` | 1.00× | 1.000× |
| `av_sum_u32` | 1.00× | 0.994× |
| `av_sum_u8` | 1.00× | 1.001× |
| `chacha20_cipher` | 1.00× | 1.006× |
| `blake3` | 1.01× | 1.002× |
| `inflate` | 1.01× | 0.976× |
| `memchr` | 1.01× | 1.005× |
| `chacha20_rng_fill` | 1.02× | 1.019× |
| `ed25519_mul` | 1.03× | 1.026× |
| `sha1` | 1.04× | 1.023× |
| **geometric mean** | **0.991×** | |

Three kernels are slower than with LLVM beyond the noise: `ed25519_mul` (1.026× over 21 paired rounds), `sha1` (1.023×) and `chacha20_rng_fill` (1.019×). For comparison, Forge v0.1.10 on the same harness and machine: **3.18×**.

### Build time on `ripgrep` 14.1.1

Cold builds, `target/` removed before each, `forge --no-store`, median of 6 interleaved runs:

| Command | cargo: wall / CPU | forge: wall / CPU | forge vs cargo (wall) |
|---|---:|---:|---:|
| `build` | 3.780 s / 14.9 s | 3.047 s / 12.8 s | **1.24×** |
| `build --release` | 7.744 s / 51.3 s | 3.705 s / 17.2 s | **2.09×** |
| `check` | 2.213 s / 6.9 s | 1.564 s / 8.8 s | **1.41×** |

Second checkout with a warm store (median of 10): `build` **0.211 s**, `build --release` **0.203 s**, 40 of 40 units from the store (first checkout into an empty store: 2.42 s / 3.72 s, median of 3).

Edit loop, one line appended to `crates/core/main.rs` before each edit step, warm store (edit steps: median of 10, `check` median of 9; the other rows: median of 5):

| Step | cargo | forge | forge vs cargo |
|---|---:|---:|---:|
| Edit, `build` | 0.423 s | 0.420 s | 1.01× |
| Edit, `build --release` | 3.021 s | 0.809 s | 3.73× |
| Edit, `check` | 0.159 s | 0.177 s | 0.90× |
| No-op `build` | 0.038 s | 0.037 s | 1.02× |
| `build` after that `check` | 0.380 s | 0.371 s | 1.02× |
| `check` again, no edit | 0.038 s | 0.036 s | 1.06× |

## Linux x86-64 (AMD Ryzen 7 PRO 8700GE, Zen 4, 16 threads)

Measured on **2026-12-11** on the `v0.2.0` release candidate (`main` at `79eb21bc`, #1150), built with `cargo build --workspace --release --locked` and installed with `forge setup --backend`. AVX-512 F, VL, BW, DQ and IFMA (with F16C) are exposed to run-time feature detection by default (#1148).

- **Machine:** AMD Ryzen 7 PRO 8700GE (Zen 4, 16 threads), Linux 6.12, in an Ubuntu 24.04 container (`podman`) with no network during builds and runs.
- **Toolchain:** `nightly-2026-11-13` (`rustc 1.102.0-nightly (8eb778d04 2026-11-12)`, LLVM 23.1.5), target `x86_64-unknown-linux-gnu`, default target CPU.
- **Runs:** interleaved between the sides, rotating which side goes first. Every run-time measurement is pinned to one core (`taskset -c 6`); builds are not pinned (`-j16`). The tables give medians, with the number of samples.
- **Correctness:** every program, kernel and project below prints the same output with both backends.

### Run time on single-file programs

The 13 programs in [`bench/programs`](../bench/programs), each compiled 5 times per backend with `rustc -Copt-level=3 -Cpanic=abort -Cdebuginfo=0` (the flags of `scripts/xsh/run bench/run.xsh --opt 3`), then run 11 times. Median wall time:

| Program | LLVM | Forge | Forge / LLVM |
|---|---:|---:|---:|
| `fannkuch` | 154.72 ms | 129.35 ms | 0.84× |
| `binary_trees` | 894.34 ms | 788.02 ms | 0.88× |
| `nbody` | 146.17 ms | 133.47 ms | 0.91× |
| `spectral_norm` | 156.65 ms | 149.60 ms | 0.95× |
| `push_bytes` | 369.78 ms | 355.54 ms | 0.96× |
| `strings` | 53.85 ms | 52.39 ms | 0.97× |
| `hashmap` | 111.73 ms | 109.87 ms | 0.98× |
| `mandelbrot` | 673.11 ms | 666.82 ms | 0.99× |
| `dyn_dispatch` | 351.85 ms | 348.62 ms | 0.99× |
| `sort` | 336.35 ms | 333.70 ms | 0.99× |
| `matmul` | 71.34 ms | 72.05 ms | 1.01× |
| `threaded_interp` | 51.85 ms | 52.53 ms | 1.01× |
| `sieve` | 169.24 ms | 177.21 ms | 1.05× |
| **geometric mean** | | | **0.964×** |

Forge's binaries take 3.6% less time than LLVM 23.1.5's (geometric mean, 0.959× on the minimum of the 11 runs). Compiling each file took LLVM 1.42× as long as Forge (geometric mean of the median of 5 compilations).

The previous measurement (2026-12-10) did not pin the runs. Pinning moved LLVM's `sieve` from 180.1 ms to 169.2 ms, while Forge's stayed at 177 ms.

### Build time on `ripgrep`, `synbench` and `realworld`

`ripgrep` 14.1.1 (`4649aa9`), [`bench/compile/synbench`](../bench/compile) and [`bench/realworld`](../bench/realworld), built with `-j16 --locked`. `cargo` is the same nightly with its LLVM backend. Wall time / CPU time (user + sys of the command and its children).

Cold builds, with `target/` removed before each one and `forge` run with `--no-store` (median of 3):

| Project | Command | cargo: wall / CPU | forge: wall / CPU | forge vs cargo (wall) |
|---|---|---:|---:|---:|
| `ripgrep` | `build` | 4.159 s / 18.6 s | 2.714 s / 17.2 s | **1.53×** |
| `ripgrep` | `build --release` | 7.132 s / 64.4 s | 3.757 s / 26.0 s | **1.90×** |
| `ripgrep` | `check` | 2.239 s / 7.1 s | 1.556 s / 10.3 s | **1.44×** |
| `synbench` | `build` | 1.755 s / 2.7 s | 1.008 s / 2.5 s | **1.74×** |
| `synbench` | `build --release` | 3.497 s / 15.9 s | 1.558 s / 4.9 s | **2.25×** |
| `synbench` | `check` | 1.103 s / 1.2 s | 0.716 s / 1.6 s | **1.54×** |
| `realworld` | `build` | 2.429 s / 10.3 s | 1.958 s / 12.5 s | **1.24×** |
| `realworld` | `build --release` | 3.364 s / 25.3 s | 2.110 s / 15.1 s | **1.59×** |
| `realworld` | `check` | 2.035 s / 6.4 s | 1.624 s / 9.2 s | **1.25×** |

`forge check` finishes sooner but uses more CPU than `cargo check`.

A fresh copy of the sources in another directory, with the store on (first checkout: 1 sample; later checkouts: median of 3):

| Project | Checkout | `forge build` | `forge build --release` |
|---|---|---:|---:|
| `ripgrep` | First, empty store | 2.409 s (40 units compiled) | 3.830 s (40 units compiled) |
| `ripgrep` | Second and later, warm store | **0.142 s** (40 of 40 units from the store) | **0.097 s** (40 of 40 from the store) |
| `synbench` | First, empty store | 1.057 s (8 units compiled) | 1.657 s (8 units compiled) |
| `synbench` | Second and later, warm store | **0.065 s** (8 of 8 units from the store) | **0.050 s** (8 of 8 from the store) |
| `realworld` | First, empty store | 1.870 s (23 units compiled) | 2.206 s (23 units compiled) |
| `realworld` | Second and later, warm store | **0.085 s** (23 of 23 units from the store) | **0.073 s** (23 of 23 from the store) |

A second `ripgrep` checkout builds 29× (dev) and 74× (release) faster than a cold Cargo build, and compiles nothing. This filesystem (ext4) cannot clone files, so the store hardlinks and copies its files into `target/`.

Edit loop in one checkout, store on, one line appended to `crates/core/main.rs` before each edit step (median of 7; release median of 5, release alternation of 3):

| Step (`ripgrep`) | cargo | forge | forge vs cargo |
|---|---:|---:|---:|
| No-op `build` | 0.024 s | 0.025 s | 0.98× |
| Edit, `build` | 0.299 s | 0.273 s | 1.10× |
| Edit, `build --release` | 2.150 s | 0.634 s | 3.39× |
| Edit, `check` | 0.118 s | 0.126 s | 0.94× |
| `build` after that `check` | 0.299 s | 0.272 s | 1.10× |
| `check` again, no edit | 0.024 s | 0.023 s | 1.01× |
| Edit, `check --release` | 0.277 s | 0.164 s | 1.69× |
| `build --release` after that `check --release` | 2.183 s | 0.642 s | 3.40× |

Alternating `build` and `check` recompiles no dependency with either tool: each step after an edit compiles the edited crate only.

Run time and size of the release binaries (41 pinned runs, median; `strip`ped size):

| Project | LLVM run | Forge run | Forge / LLVM | LLVM stripped | Forge stripped | Change |
|---|---:|---:|---:|---:|---:|---:|
| `synbench` | 39.01 ms | 32.65 ms | 0.84× | 1,298,968 B | 1,055,200 B | -18.8% |
| `realworld` | 14.81 ms | 14.17 ms | 0.96× | 2,045,784 B | 1,823,936 B | -10.8% |
| `ripgrep` | 4.14 ms | 4.09 ms | 0.99× | 5,184,624 B | 4,218,056 B | -18.6% |

The dev and release binaries of all three tools print the same output.

### Crypto, hash and auto-vectorization kernels

20 kernels over published crates (`sha2` 0.10.9, `sha1` 0.10.7, `blake3` 1.8.9 with its `pure` feature, `memchr` 2.8.4, `rand_chacha` 0.3.1, `chacha20` 0.9.1, `xxhash-rust` 0.8.21, `ahash` 0.8.17, `crc32fast` 1.5.6, `curve25519-dalek` 4.1.3, `miniz_oxide` 0.8.9) and seven iterator loops over a slice. `cargo build --release` against `forge build --release --no-store --no-llvm-fallback`, with the prebuilt standard library in both. One process pinned to one core, 12 interleaved runs (rotating order) of 7 repetitions, median. *Without AVX-512* is the same Forge build with `FORGE_X86_EXPOSE=avx,avx2,fma` (before #1158; the same setting is now `avx,avx2,fma,ext`). The checksums of every kernel are the same in every build.

This harness was written for these measurements and is self-contained. It is not in the repository, so these numbers have no script here to reproduce them.

| Kernel | Forge / LLVM | without AVX-512 |
|---|---:|---:|
| `av_max_u32` (`iter().copied().max()`) | 0.26× | 0.26× |
| `av_min_u32` (`iter().copied().min()`) | 0.26× | 0.26× |
| `av_sum_u8_widen_u32` (`map(\|&x\| x as u32).sum()`) | 0.48× | 0.48× |
| `av_sum_u32` (`iter().sum()`) | 0.51× | 0.52× |
| `av_fold_u32` (`fold(0, u32::wrapping_add)`) | 0.51× | 0.52× |
| `av_sum_u8` (`iter().sum()`) | 0.52× | 0.52× |
| `blake3` | 0.94× | 0.94× |
| `ahash` | 0.94× | 0.95× |
| `inflate` (`miniz_oxide`) | 0.97× | 0.98× |
| `xxh3_128` | 0.99× | 0.98× |
| `xxh3_64` | 0.99× | 0.99× |
| `sha256` | 0.99× | 1.00× |
| `memchr` | 1.00× | 1.00× |
| `av_for_sum_u32` (a `for` loop) | 1.00× | 1.00× |
| `sha1` | 1.00× | 1.00× |
| `crc32` (`crc32fast`) | 1.00× | 1.97× |
| `ed25519_mul` (`curve25519-dalek`) | 1.00× | 1.59× |
| `sha512` | 1.02× | 1.02× |
| `chacha20_cipher` (`chacha20`) | 1.03× | 1.03× |
| `chacha20_rng_fill` (`rand_chacha`) | 1.07× | 1.07× |
| **geometric mean** | **0.761×** | 0.807× |

16 of the 20 kernels run at LLVM's speed or faster. Exposing AVX-512 to run-time detection brings `crc32` (`crc32fast`, VPCLMULQDQ) from 1.97× to 1.00× and `ed25519_mul` (`curve25519-dalek`, AVX-512 IFMA) from 1.59× to 1.00×, and no kernel gets slower with it by more than 0.8%. Four kernels are still slower than with LLVM: `chacha20_rng_fill` (1.067×), `chacha20_cipher` (1.035×), `sha512` (1.016×) and `ed25519_mul` (1.005×).

The same harness gave a geometric mean of 1.06× on 2026-12-10 (`1b063eb`), 1.16× with #1122 (`10b3363`) and 2.00× before it (`efadc75`). Forge v0.1.10 measures **4.31×** here: it masks AVX2, FMA and VPCLMULQDQ at run time and predates the vectorizer work of December 2026.

## Our fork on XSH (AMD Ryzen 9 9950X, Zen 5, 32 threads)

Measured on **2026-12-25** with this fork's `release-a6481734` (0.2.4), its predecessor `94103cd` (0.2.3) and plain Cargo.

- **Workload:** `build -p xsh -p xsht` of XSH at `94356c26`, `dev` profile (opt level 0, no debug information), 240 units, `nightly-2026-11-09`, `x86_64-unknown-linux-musl`, no LLVM fallback.
- **Machine:** a shared production host on Alpine Linux with `ext4`, so files are hard-linked and not reflinked. Compare CPU time first: wall time varied with other work.
- **Runs:** interleaved with a rotating order. Medians.

### Parallel worktrees

Four worktrees share one Forge store. Each of the last three starts with an edit of its own (3 rounds):

| Step | LLVM wall | Forge wall | LLVM CPU | Forge CPU |
|---|---:|---:|---:|---:|
| First worktree | 80.0 s | 52.3 s | 344 s | 423 s |
| Three more, built at the same time | 111.1 s | 47.2 s | 1,283 s | 309 s |
| One more edit in all four at the same time | 31.9 s | 43.9 s | 69 s | 293 s |
| Disk for the four targets and the store | 10.1 GB | 10.2 GB | | |

### An unchanged checkout elsewhere

One run each. All 240 units come from the store, 1.21 GB:

| Build | Wall |
|---|---:|
| First, empty store | 57.5 s |
| Another path | 3.6 s |
| Another path and a copied store | 1.4 s |
| Another path and a copied Rust toolchain | 1.8 s |

### Edits in a warm checkout

7 rounds for the first three rows and 4 for the others. The first three each add a line, after an earlier edit elsewhere:

| Edit | LLVM wall | Forge wall | LLVM CPU | Forge CPU |
|---|---:|---:|---:|---:|
| `src/runtime/process.rs` | 15.4 s | 16.1 s | 28.4 s | 69.7 s |
| `src/runtime/eval/lower.rs` | 12.9 s | 15.3 s | 20.4 s | 52.8 s |
| `crates/xsht/src/lint.rs` | 2.6 s | 2.7 s | 5.0 s | 8.5 s |
| `lower.rs`, a constant changes and no line moves | 10.9 s | 11.0 s | 18.1 s | 25.0 s |
| `lower.rs`, a line is added | 19.0 s | 18.2 s | 25.9 s | 64.5 s |

Moving the lines below an edit costs Forge about 40 s of CPU and LLVM about 8. Turning off the session cache (`FORGE_STORE_INCREMENTAL=0`) changes nothing here. The cause is fixed since, see the next section; these rows are from before the fix.

0.2.3 and 0.2.4 are equal within the noise in every row that measured both.

### Units rebuilt after an edit, before and after the FRG-9 fix

At opt level 0, Forge read the optimized MIR of every function that a unit calls in another unit, to learn whether it only returns through cold code. The unit then depended on that MIR, which holds the absolute position of each `?`, so moving a function compiled its callers again. The fast `-O0` path has no use for the answer and no longer asks.

Measured on **2026-12-26** on a cloud container (x86-64, 4 CPUs, 15 GB, load 1.4 to 2.3, not a qualified benchmark host). XSH at `778939ea`, the same packages, profile, target and nightly as above, Cargo with the plugin and `-Zthreads=4`. 4 interleaved rounds with a rotating order. CPU is user and system time of the whole build, as medians with the range. "Again" is a second copy of the backend before the fix, for noise:

| Edit in `lower.rs` | | LLVM | Before | Again | After |
|---|---|---:|---:|---:|---:|
| A line is added at the top | units rebuilt, of 256 | 4 | 22 | 22 | 4 |
| | CPU | 30.7 s (30.0 to 38.3) | 42.1 s (38.3 to 48.9) | 40.9 s (38.6 to 46.0) | 32.4 s (31.7 to 33.1) |
| A constant changes | units rebuilt, of 256 | 1 | 4 | 4 | 1 |
| | CPU | 28.5 s (28.3 to 29.0) | 29.2 s (28.4 to 30.2) | 29.6 s (28.5 to 31.4) | 30.8 s (28.5 to 33.1) |

After the fix Forge rebuilds as many units as LLVM. An added line costs 1.05 times LLVM's CPU (median of the rounds' ratios), where it cost 1.27 times before. The changed constant shows no difference beyond the noise. The table above has a larger ratio, 2.5, from a host with 32 threads; the fix has not been measured there.

## Reproduce

`scripts/xsh/run` runs a script with the XSH runtime pinned in `scripts/xsh/xsh-runtime.lock`, which it downloads and verifies on first use. The lock covers macOS arm64 and Linux x86-64 and arm64.

```sh
scripts/xsh/run bench/run.xsh --opt 3                       # run time + compile time, 13 programs
scripts/xsh/run bench/compile.xsh                           # syn, dev + release, both backends
scripts/xsh/run bench/compile.xsh --crate bench/realworld --run-args
scripts/xsh/run bench/forge_cargo.xsh --forge target/release/forge --plugin target/release/librustc_codegen_forge.dylib
scripts/xsh/run bench/worktree_cache.xsh --help   # second-checkout builds with a shared store
scripts/xsh/run tests/corpus/run.xsh                        # 185 registry crates + 13 programs, LLVM vs Forge
```

[`bench/frontend-overhead.md`](../bench/frontend-overhead.md) explains how to separate frontend cost from backend cost.
