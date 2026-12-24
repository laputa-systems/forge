# Cross-compilation

`forge` compiles these targets with the Forge backend. Pass `--target <triple>` to any build command. `forge` also reads Cargo's `build.target` and `CARGO_BUILD_TARGET`.

## Supported targets

Each target needs its standard library in the plugin's toolchain:

```sh
rustup target add --toolchain nightly-2026-11-13 <triple>
```

| Target | What else you need |
|---|---|
| `aarch64-apple-darwin` | Native on Apple Silicon |
| `aarch64-unknown-linux-musl` | **Nothing**: static binary linked with the bundled `rust-lld` |
| `x86_64-unknown-linux-musl` | **Nothing**: static binary linked with the bundled `rust-lld` |
| `aarch64-unknown-linux-gnu` | Native on Linux. From a Mac, a Linux linker (see below) |
| `x86_64-unknown-linux-gnu` | Native on Linux. From a Mac, a Linux linker (see below) |

During cross-compilation, build scripts and proc-macros (and their dependencies) are compiled for the host, because they run while cargo builds: build scripts with LLVM, proc-macros and their dependencies with Forge on macOS and Linux glibc hosts (with LLVM elsewhere, or with `--no-host-macros`). See [Which backend compiles a unit](cli.md#which-backend-compiles-a-unit).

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
