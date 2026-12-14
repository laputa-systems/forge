# Cross-compilation

`forge` compiles these targets with the Forge backend. Pass `--target <triple>` to any build command, or use [`forge cross`](#forge-cross) and [`forge dist`](#forge-dist) with short names. `forge` also reads Cargo's `build.target` and `CARGO_BUILD_TARGET`.

## Supported targets

Each target needs its standard library in the plugin's toolchain:

```sh
rustup target add --toolchain nightly-2026-11-13 <triple>
```

| Target | Short name | What else you need |
|---|---|---|
| `aarch64-apple-darwin` | `macos-arm64` | Native on Apple Silicon |
| `aarch64-unknown-linux-musl` | `linux-arm64` | **Nothing**: static binary linked with the bundled `rust-lld` |
| `x86_64-unknown-linux-musl` | `linux-x64` | **Nothing**: static binary linked with the bundled `rust-lld` |
| `aarch64-unknown-linux-gnu` | `linux-arm64-gnu` | Native on Linux. From a Mac, a Linux linker (see below) |
| `x86_64-unknown-linux-gnu` | `linux-x64-gnu` | Native on Linux. From a Mac, a Linux linker (see below) |

`macos` is `macos-arm64`. Short names without an architecture use the host's: `linux` / `linux-musl`, `linux-gnu`, and `host`. `all-desktop` expands to `macos-arm64`, `linux-x64` and `linux-arm64`.

During cross-compilation, build scripts and proc-macros (and their dependencies) are compiled for the host, because they run inside the compiler: build scripts with LLVM, proc-macros and their dependencies with Forge on macOS and Linux glibc hosts (with LLVM elsewhere, or with `--no-host-macros`).

## Static Linux binaries (musl)

```sh
rustup target add --toolchain nightly-2026-11-13 x86_64-unknown-linux-musl
forge build --release --target x86_64-unknown-linux-musl
```

When the target differs from the host and you have not set a linker, `forge` links with rustc's bundled `rust-lld` (`-Clinker=rust-lld -Clinker-flavor=ld.lld`) and the target's self-contained CRT, libc and libunwind from rustup. You don't need Docker or a cross GCC. An explicit `-Clinker` or `-Clink-self-contained=no` turns this off.

## Linux glibc from a Mac

`aarch64-unknown-linux-gnu` and `x86_64-unknown-linux-gnu` link against the system's glibc, so they need a Linux linker. The repository's scripts use a container:

```sh
. scripts/linux/env.sh                                # sets the container's linker
forge build --release --target aarch64-unknown-linux-gnu
```

On a Linux host, these are native targets and need nothing else. x86-64 code needs an x86-64-v2 CPU (SSE4.2, POPCNT).

## `forge cross`

```sh
forge cross linux-musl                     # forge build --target <host-arch>-unknown-linux-musl
forge cross linux-arm64 check
forge cross linux-x64 build --release
```

Runs any Cargo command with `--target`, using the short names above. Without a target, it behaves like `forge dist`.

## `forge dist`

```sh
forge dist --targets macos-arm64,linux-x64 --checksums
```

```text
forge dist: demo 1.2.3 (profile release) -> /work/demo/dist
  target                      artifact                                          size  sha256        time  status
  aarch64-apple-darwin        demo-1.2.3-aarch64-apple-darwin.tar.gz        146.7 kB  17c001ef67b3  0.4s  ok
  x86_64-unknown-linux-musl   demo-1.2.3-x86_64-unknown-linux-musl.tar.gz   214.5 kB  8418c8e46794  0.4s  ok
  checksums: /work/demo/dist/SHA256SUMS
```

- **Artifacts:** `<name>-<version>-<triple>.tar.gz`. Binaries are stripped copies, and the target directory keeps the originals.
- **`SHA256SUMS`** is always written and works with `sha256sum -c` and `shasum -a 256 -c`. It keeps lines from earlier runs whose files still exist, so you can build targets one machine at a time. `--checksums` also writes `<artifact>.sha256` files.
- **Reproducible:** `forge` writes the archives itself, with no `tar` or `zip` needed. Entries are in a fixed order with no owner and one timestamp (`SOURCE_DATE_EPOCH`, otherwise 2006-07-24). The same binaries always produce the same checksums.
- **Safe output:** artifacts are written under a temporary name and renamed into place. A symlink in the output directory is replaced, never written through. Concurrent runs that share an output directory take turns (`.SHA256SUMS.lock`).
- `--dry-run` prints the plan, including missing `rustup` targets, and builds nothing.

All options: [CLI reference → `forge dist`](cli.md#forge-dist).
