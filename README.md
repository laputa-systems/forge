# Forge

Drop-in Rust compiler and build cache, with no LLVM. Type `forge` wherever you'd type `cargo`.

Licensed under [MIT or Apache-2.0](#license).

<p align="center">
  <a href="#install">Install</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#why-forge">Why Forge?</a> &nbsp;·&nbsp;
  <a href="#documentation">Docs</a>
</p>

Forge is a code generation backend for `rustc`, written in Rust, plus a `forge` CLI that wraps Cargo. Your `Cargo.toml`, `Cargo.lock` and workspaces stay as they are. `forge build --release` runs the real Cargo, compiles your code with Forge instead of LLVM, and shares every compiled crate through a content-addressed store in `~/.forge/store`.

## Install

The fleet installs Forge from the archives this repository publishes for [`laputa-systems/buildlib`](https://github.com/laputa-systems/buildlib): `forge` and its backend for `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` and `aarch64-apple-darwin`. Each `main` commit whose `CI` run passed is released automatically as a `release-<sha>` pre-release. The Linux archives publish first; the Darwin archive and the completed `SHA256SUMS` follow on the same release, so pin a release with `buildlib tools lock forge release-<sha>` only once its `SHA256SUMS` lists all three targets. [`setup/`](setup/README.md) is the CI action that installs one. To build it yourself, see below.

### Owned Linux runtimes

Linux Buildlib archives include two opt-in static PIE sysroots. The
`runtime/crabc-abort` profile uses immediate abort and skips panic hooks.
`runtime/crabc-unwind` preserves hooks, backtraces, unwinding and cleanup
with Crabc's Rust unwinder. Use the plugin, sysroot and link scripts from
the same installation. Keep the target and rustc commit from its manifest.

After Buildlib verifies and installs the archive, check its runtime files
from the installation root. For the terminal builds select the abort profile.

```sh
export FORGE=$(dirname "$(dirname "$(command -v forge)")")
cd "$FORGE"
sha256sum -c runtime/SHA256SUMS
export PLUGIN="$FORGE/lib/librustc_codegen_forge.so"
export FORGE_SYSROOT="$FORGE/runtime/crabc-abort"
(cd "$FORGE_SYSROOT" && sha256sum -c SHA256SUMS)
```

The diagnostic link requires `FORGE_CRABC_PROFILE=crabc-unwind` and
`-Cpanic=unwind`. See [the native probe](scripts/linux/crabc-abort.sh)
for the linker environment and the map and ELF checks. Static recovery
does not qualify shared objects. The Crabc source revision is recorded in
`runtime/crabc.commit`. Change [its pin](setup/crabc.commit) only with
fresh native checks on both architectures.

### From source

`rust-toolchain.toml` pins `nightly-2026-11-13` for developing Forge itself. The published releases ship the backend for `nightly-2026-11-09`, the other nightly the backend builds for.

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

On a musl host, `--host-macros` and `--no-host-macros` change nothing: LLVM compiles proc-macros, and the host side's libraries of a cross or `panic = "abort"` build. In an unwinding build for this machine (cargo's default, and tests), Forge compiles every unit but proc-macros, build scripts included. See [Which backend compiles a unit](docs/cli.md#which-backend-compiles-a-unit).

## Quick start

In any Rust project:

```sh
forge build --release          # cargo build, with the Forge backend and the shared store
forge test --fast              # each test in its own process, in parallel
forge watch                    # re-runs `forge check` whenever a source file changes
```

Every other Cargo command works too (`forge run`, `forge clippy`, `forge doc`, `forge install`, ...). See the [CLI reference](docs/cli.md).

Profile-guided optimization is built in: build with `FORGE_PGO_GEN=<dir>`, run the program, then build again with `FORGE_PGO_USE=<dir>`. See [Profile-guided optimization](docs/cli.md#profile-guided-optimization-pgo).

### Turbo mode (`FORGE_TURBO=true`)

Set `FORGE_TURBO=true` (or `1`) to opt into Forge's preview speedups with one switch. These features are being hardened to become default-on in a future release, and any individual variable can still override `FORGE_TURBO` (for example, `FORGE_TURBO=true FORGE_FAST_NOOP=0`).

```sh
FORGE_TURBO=true forge build --release
```

| Flag | Values | What it enables |
|---|---|---|
| `FORGE_FAST_NOOP` | `1` \| `shadow` \| `0` | Direct no-op build seal: skips spawning Cargo when a build/check is provably clean (`shadow` runs Cargo and logs any disagreement) |
| `FORGE_CGU_CACHE` | `1` \| `verify` \| `0` | Per-CGU function opt/codegen cache at `O1+`: reuses unchanged function bodies on incremental edits (`verify` checks byte-for-byte parity) |
| `FORGE_LINKER` | `auto` \| `wild` \| `mold` \| `lld` \| `system` | Fast linker selection with automatic fallback (`auto` tries `wild`, then `mold`, then `rust-lld` on Linux GNU; explicit `FORGE_LINKER`, `FORGE_NO_LLD=1`, and `[build] linker` in `config.toml` take precedence over `FORGE_TURBO`) |

See [CLI reference -> Environment variables](docs/cli.md#environment-variables) for full precedence and troubleshooting details (`forge doctor` shows the active `turbo` state).

## Why Forge?

- **Native Rust backend, no libLLVM.** Forge lowers rustc's MIR to its own SSA IR, optimizes it, and emits AArch64 and x86-64 machine code directly. The plugin links 0 MB of `libLLVM`.
- **Shared copy-on-write store.** A crate compiled once is reused by every checkout that needs the same build, as a copy-on-write clone on macOS APFS and Linux filesystems with reflink support, and a plain copy elsewhere. On `synbench`, a second git worktree builds in **0.17 s** where Cargo takes 7.11 s (**42× faster**). On `realworld`, warm one-line edits are **2.2× faster** (0.25 s) and no-op rebuilds take **34 ms**.
- **Smaller, faster binaries.** Compared with rustc + LLVM 23.1.5: **−21%** binary size and **−21% to −28%** run time on the headline benchmarks. Forge has also compiled `rustc` itself: **72 s** to build and link, an **89 MB** binary (LLVM: 232 MB).
- **Native hosts.** macOS on Apple Silicon. Linux on arm64 and x86-64 (glibc, and musl from source).
- **5 targets out of the box.** macOS on Apple Silicon, static `linux-musl` (cross-linked with the bundled `rust-lld`, nothing to install) and Linux glibc, on Arm64 and x86-64. See [Cross-compilation](docs/cross-compilation.md).

The headline numbers were measured on an Apple M4 Pro (`nightly-2026-11-13`, interleaved medians). [Benchmarks](docs/benchmarks.md) covers the method and the full tables. On the `v0.2.0` release candidate (`79eb21bc`, 2026-12-11), the 13 single-file programs of `bench/programs` run at 0.955× LLVM's time on an Apple M4 Pro and 0.964× on a Zen 4 Ryzen, and 20 crypto, hash and auto-vectorization kernels at 0.991× and 0.761×. On x86-64, AVX-512 (F, VL, BW, DQ, IFMA) is now exposed to run-time feature detection by default.

## Built-in tools

These ship inside the one `forge` binary, so there is nothing else to install or compile.

| Command | What it does | Replaces |
|---|---|---|
| [`forge watch`](docs/cli.md#forge-watch) | Re-runs commands when sources change (FSEvents / inotify, no polling) | `cargo-watch` |
| [`forge test --fast`](docs/cli.md#forge-test---fast) | Runs each test in its own process, in parallel, with retries, timeouts and JUnit output | `cargo-nextest` |
| [`forge size`](docs/cli.md#forge-size--forge-bloat) / `bloat` | Breaks down sections, functions and crates of ELF and Mach-O files, and diffs them against a baseline | `cargo-bloat` |
| [`forge timings`](docs/cli.md#forge-timings) | Shows per-crate build time, store hits, backend phases and the critical path, with an HTML timeline | `cargo build --timings` |
| [`forge audit`](docs/cli.md#forge-audit) | Checks against RustSec advisories, checks licenses, writes a CycloneDX / SPDX SBOM | `cargo-audit`, `cargo-deny` |
| [`forge unused`](docs/cli.md#forge-unused) / [`outdated`](docs/cli.md#forge-outdated) | Finds unused dependencies and newer releases on crates.io | `cargo-machete`, `cargo-outdated` |
| [`forge store`](docs/cli.md#forge-store) `verify` / `gc` | Rehashes and quarantines damaged store entries and prunes old ones | `sccache` |
| [`forge cache doctor`](docs/cli.md#forge-cache-doctor) | Reports workspace incremental storage and previews optional local budgets on Linux and macOS | — |
| [`forge du`](docs/cli.md#forge-du) | Shows how much disk space a `target/` really uses, counting shared clones once | — |
| [`forge doctor`](docs/cli.md#forge-doctor) | Checks the installation and says how to fix each problem | — |

## Documentation

| Guide | Contents |
|---|---|
| [CLI reference](docs/cli.md) | Every command and flag: Cargo commands, built-in tools, store, setup, IR tools |
| [Cross-compilation](docs/cross-compilation.md) | The supported targets, zero-setup musl, Apple |
| [Security](docs/security.md) | Store integrity and permissions, backend trust checks, stack protector, `forge audit` |
| [Architecture](docs/architecture.md) | Crate map, the compilation pipeline, whole-program LTO, environment variables |
| [Benchmarks](docs/benchmarks.md) | Method and results: Cargo vs MBX vs Forge, LLVM 23.1.5, `rustc` built by Forge, the `v0.2.0` release candidate on Apple M4 Pro and Zen 4 |
| [Official rustc tests](docs/rustc-tests.md) | Upstream `core`, `alloc`, `std`, and `rust-lang/rust` `tests/ui` pass rates on Linux x86-64 and macOS arm64, and the runner |
| [Engineering notes](docs/engineering-notes.md) | The detailed design and measurement log (unwinding, debug info, Linux, store internals) |
| [Scalar `f16`](docs/f16.md) | Half-precision support and how to validate it |
| [x86-64 CPU features](docs/x86-64-cpu-features.md) | Which CPU features run-time detection reports under Forge, which stay masked and why, and `FORGE_X86_EXPOSE` |

Per-crate notes: [`forge-opt`](crates/forge-opt/README.md) (optimizer passes) and [`forge-aarch64`](crates/forge-aarch64/README.md) (AArch64 backend). Design rationale: [ARCHITECTURE.md](ARCHITECTURE.md).

## Status

The Forge backend builds for two nightlies: **`nightly-2026-11-13`**, which Forge is developed with, and **`nightly-2026-11-09`**, which the releases ship. Forge picks the installed plugin that matches the active toolchain, chosen by `rust-toolchain.toml`, `RUSTUP_TOOLCHAIN`, `forge +<toolchain>` or `rustup`'s default. A project pin or `rustup` default that no plugin matches is passed over for a plugin's nightly; `forge +<toolchain>`, or a `RUSTUP_TOOLCHAIN` naming another nightly, is used as given and builds with LLVM. Anything Forge cannot compile yet falls back to LLVM, one crate at a time, with one `forge: warning:` line naming the crate and the reason. That fallback covers build scripts, proc-macros by default, and a few crates such as `portable-atomic`'s 128-bit atomics. `forge build --llvm` compiles everything with LLVM.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Report security issues as described in [SECURITY.md](SECURITY.md).
