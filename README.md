<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/header-dark.png">
    <img alt="Forge" src="assets/brand/header-light.png" width="420" height="120">
  </picture>
</p>

<h3 align="center">Drop-in Rust compiler &amp; build cache. Zero LLVM.</h3>

<p align="center">Type <code>forge</code> wherever you'd type <code>cargo</code>.</p>

<p align="center">
  <a href="https://forge.prismsdk.dev/"><img alt="Website: forge.prismsdk.dev" src="https://img.shields.io/badge/website-forge.prismsdk.dev-c2410c?style=for-the-badge&labelColor=1f2430"></a>
</p>

<p align="center">
  <a href="https://github.com/0xtlt/forge/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/0xtlt/forge?style=flat&label=release&labelColor=0d1117&color=c2410c"></a>&nbsp;
  <a href="#install"><img alt="Platforms: macOS arm64 · Linux x86-64 and arm64" src="https://img.shields.io/badge/macOS%20%C2%B7%20Linux-arm64%20%C2%B7%20x86--64-1f2430?style=flat&labelColor=0d1117"></a>&nbsp;
  <a href="#license"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-1f2430?style=flat&labelColor=0d1117"></a>
</p>

<p align="center">
  <a href="#install">Install</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#why-forge">Why Forge?</a> &nbsp;·&nbsp;
  <a href="#documentation">Docs</a>
</p>

Forge is a code generation backend for `rustc`, written in Rust, plus a `forge` CLI that wraps Cargo. Your `Cargo.toml`, `Cargo.lock` and workspaces stay as they are. `forge build --release` runs the real Cargo, compiles your code with Forge instead of LLVM, and shares every compiled crate through a content-addressed store in `~/.forge/store`.

## Install

The fleet installs Forge from the archives this repository publishes for [`laputa-systems/buildlib`](https://github.com/laputa-systems/buildlib): `forge` and its backend for `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` and `aarch64-apple-darwin`. [`setup/`](setup/README.md) is the CI action that installs one. To build it yourself, see below.

### From source

`rust-toolchain.toml` pins `nightly-2026-11-13` for developing Forge itself. The backend also builds for stable Rust `1.100.1` and `1.99.1` (build either with `RUSTC_BOOTSTRAP=1 cargo +<version> build --release -p rustc_codegen_forge --target-dir target-stable` and register it with `forge setup --backend target-stable/release/librustc_codegen_forge.{dylib,so}`).

```sh
git clone https://github.com/laputa-systems/forge.git && cd forge
cargo build --release -p rustc_codegen_forge -p forge-tool
target/release/forge setup     # installs the plugin and forge in ~/.forge, and says if PATH needs a change
forge doctor                   # one pass/warn/FAIL line per check, exits 1 if the install is broken
```

**Linux musl hosts:** on a musl Linux host such as Alpine, rustup's rustc is `x86_64-unknown-linux-musl` or `aarch64-unknown-linux-musl` and links musl dynamically, because it loads `librustc_driver` as a shared library. The plugin is loaded into that rustc, so it is a shared library too: build it with `crt-static` off. `forge` itself has no such constraint and stays a static executable, the musl default.

```sh
apk add curl gcc git musl-dev    # Alpine: rustup and a C toolchain
RUSTFLAGS="-C target-feature=-crt-static" cargo build --release -p rustc_codegen_forge --target-dir target-plugin
cargo build --release -p forge-tool        # static-pie
target/release/forge setup --backend target-plugin/release/librustc_codegen_forge.so
forge doctor
```

Proc-macros and build scripts stay on LLVM on a musl host (`--host-macros` is for macOS and Linux glibc hosts).

## Quick start

In any Rust project:

```sh
forge build --release          # cargo build, with the Forge backend and the shared store
forge test --fast              # each test in its own process, in parallel
forge watch                    # re-runs `forge check` whenever a source file changes
```

Every other Cargo command works too (`forge run`, `forge clippy`, `forge doc`, `forge install`, ...). See the [CLI reference](docs/cli.md).

## Why Forge?

- **Native Rust backend, no libLLVM.** Forge lowers rustc's MIR to its own SSA IR, optimizes it, and emits AArch64, x86-64 and WebAssembly machine code directly. The plugin links 0 MB of `libLLVM`.
- **Shared copy-on-write store.** A crate compiled once is reused by every checkout that needs the same build, as a copy-on-write clone on macOS APFS, Linux filesystems with reflink support and Windows Dev Drives (ReFS), and a plain copy elsewhere. An optional S3-compatible remote cache (AWS S3, Cloudflare R2, MinIO, Tigris, Garage, and others — embedded via `rustls` backed by `aws-lc-rs` and statically linked `zstd`, with zero system `curl` or `openssl-sys` runtime dependency) can layer behind the local store for teams and CI. On `synbench`, a second git worktree builds in **0.17 s** where Cargo takes 7.11 s (**42× faster**). On `realworld`, warm one-line edits are **2.2× faster** (0.25 s) and no-op rebuilds take **34 ms**.
- **Smaller, faster binaries.** Compared with rustc + LLVM 23.1.5: **−20% to −52%** binary size and **−21% to −28%** run time on the headline benchmarks. Forge has also compiled `rustc` itself: **72 s** to build and link, an **89 MB** binary (LLVM: 232 MB).
- **Native hosts.** macOS on Apple Silicon. Linux on arm64 and x86-64 (glibc, and musl from source). Windows x64 is experimental (`FORGE_EXPERIMENTAL_WINDOWS=1`).
- **9 targets out of the box, plus 2 experimental.** macOS on Apple Silicon, static `linux-musl` (cross-linked with the bundled `rust-lld`, nothing to install), Linux glibc, `wasm32-unknown-unknown`, `wasm32-wasip1`, `wasm32-wasip1-threads` (threads and atomics) and `wasm32-wasip2` (WASI 0.2 components). WebAssembly 2.0 is the baseline, with the Wasm 3.0 features `relaxed-simd`, `tail-call`, `atomics` and `exception-handling` (`panic=unwind`) on request; legacy Wasm 1.0/MVP builds fall back to LLVM. Windows MSVC and GNU need `FORGE_EXPERIMENTAL_WINDOWS=1`. See [Cross-compilation](docs/cross-compilation.md).

The headline numbers come from [forge.prismsdk.dev](https://forge.prismsdk.dev/) (Apple M4 Pro, `nightly-2026-11-13`, interleaved medians). [Benchmarks](docs/benchmarks.md) covers the method and the full tables. On the `v0.2.0` release candidate (`79eb21bc`, 2026-12-11), the 13 single-file programs of `bench/programs` run at 0.955× LLVM's time on an Apple M4 Pro and 0.964× on a Zen 4 Ryzen, and 20 crypto, hash and auto-vectorization kernels at 0.991× and 0.761×. On x86-64, AVX-512 (F, VL, BW, DQ, IFMA) is now exposed to run-time feature detection by default.

## Built-in tools

These ship inside the one `forge` binary, so there is nothing else to install or compile.

| Command | What it does | Replaces |
|---|---|---|
| [`forge docker`](docs/docker.md) | Writes a multi-stage Dockerfile with cached dependency layers, compiled by Forge in the image | `cargo-chef` |
| [`forge watch`](docs/cli.md#forge-watch) | Re-runs commands when sources change (FSEvents / inotify / ReadDirectoryChangesW, no polling) | `cargo-watch` |
| [`forge test --fast`](docs/cli.md#forge-test---fast) | Runs each test in its own process, in parallel, with retries, timeouts and JUnit output | `cargo-nextest` |
| [`forge size`](docs/cli.md#forge-size--forge-bloat) / `bloat` | Breaks down sections, functions and crates of ELF, Mach-O, PE and Wasm files, and diffs them against a baseline | `cargo-bloat` |
| [`forge timings`](docs/cli.md#forge-timings) | Shows per-crate build time, store hits, backend phases and the critical path, with an HTML timeline | `cargo build --timings` |
| [`forge audit`](docs/cli.md#forge-audit) | Checks against RustSec advisories, checks licenses, writes a CycloneDX / SPDX SBOM | `cargo-audit`, `cargo-deny` |
| [`forge unused`](docs/cli.md#forge-unused) / [`outdated`](docs/cli.md#forge-outdated) | Finds unused dependencies and newer releases on crates.io | `cargo-machete`, `cargo-outdated` |
| [`forge dist`](docs/cli.md#forge-dist) / [`cross`](docs/cli.md#forge-cross) | Builds reproducible release archives with `SHA256SUMS` for many targets in one command | `cargo-dist`, `cross` |
| [`forge store`](docs/cli.md#forge-store) `verify` / `gc` / `s3 check` | Rehashes and quarantines damaged store entries, prunes old ones, and checks S3 remote cache connectivity | `sccache` |
| [`forge du`](docs/cli.md#forge-du) | Shows how much disk space a `target/` really uses, counting shared clones once | — |
| [`forge doctor`](docs/cli.md#forge-doctor) | Checks the installation and says how to fix each problem | — |

## Documentation

| Guide | Contents |
|---|---|
| [CLI reference](docs/cli.md) | Every command and flag: Cargo commands, built-in tools, store, setup, IR tools |
| [Docker](docs/docker.md) | `forge docker init / build / prepare / cook`, BuildKit caches, static `scratch` and `distroless` images |
| [Cross-compilation](docs/cross-compilation.md) | The supported targets, zero-setup musl, Windows, WebAssembly and Apple, `forge dist` / `forge cross` |
| [Security](docs/security.md) | Store integrity and permissions, backend trust checks, stack protector, `forge audit` |
| [Architecture](docs/architecture.md) | Crate map, the compilation pipeline, whole-program LTO, environment variables |
| [Benchmarks](docs/benchmarks.md) | Method and results: Cargo vs MBX vs Forge, LLVM 23.1.5, `rustc` built by Forge, the `v0.2.0` release candidate on Apple M4 Pro, Zen 4 and GitHub Actions |
| [Official rustc tests](docs/rustc-tests.md) | Upstream `core`, `alloc`, `std`, and `rust-lang/rust` `tests/ui` pass rates on Linux x86-64 and macOS arm64, and the runner |
| [Engineering notes](docs/engineering-notes.md) | The detailed design and measurement log (unwinding, debug info, Linux, Windows, store internals) |
| [Scalar `f16`](docs/f16.md) | Half-precision support and how to validate it |
| [x86-64 CPU features](docs/x86-64-cpu-features.md) | Which CPU features run-time detection reports under Forge, which stay masked and why, and `FORGE_X86_EXPOSE` |

Per-crate notes: [`forge-opt`](crates/forge-opt/README.md) (optimizer passes) and [`forge-aarch64`](crates/forge-aarch64/README.md) (AArch64 backend). Design rationale: [ARCHITECTURE.md](ARCHITECTURE.md).

## Status

Forge ships prebuilt backends for **stable Rust (`1.100.1` and `1.99.1`)** and **nightly (`nightly-2026-11-13`)** and picks the matching plugin automatically for the active toolchain (selecting `1.100.1` when `rustup`'s default is `stable` and there is no `rust-toolchain.toml`; projects pinned to `1.99.1` or `nightly-2026-11-13` via `rust-toolchain.toml`, `RUSTUP_TOOLCHAIN`, or `forge +<toolchain>` automatically load their matching plugin). On stable toolchains (`1.100.1`, `1.99.1`), `RUSTC_BOOTSTRAP=1` is scoped strictly to the wrapped `rustc`/`rustdoc` invocations that load `-Zcodegen-backend=...` (plus Cargo's internal read-only `-Zunstable-options` config/`--unit-graph` queries when needed) — it is never exposed to the main Cargo build, `build.rs`, user proc-macros, LLVM-fallback crates, or `rustc` probes. Stable builds are for stable Rust code: because `RUSTC_BOOTSTRAP=1` is set on Forge-compiled crates (and not on build scripts or LLVM-fallback crates), use `forge +nightly-2026-11-13` or a `rust-toolchain.toml` for crates that use `#![feature(...)]`. Anything Forge cannot compile yet falls back to LLVM, one crate at a time, with one `forge: warning:` line naming the crate and the reason. That fallback covers build scripts, proc-macros by default, and a few crates such as `portable-atomic`'s 128-bit atomics. `forge build --llvm` compiles everything with LLVM.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Report security issues as described in [SECURITY.md](SECURITY.md).
