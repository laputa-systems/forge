# Forge for the Laputa fleet

This is the Laputa fork of [0xtlt/forge](https://github.com/0xtlt/forge):
a Rust codegen backend and Cargo wrapper with a shared build store. Our
first consumer is XSH. [AGENTS.md](AGENTS.md) describes the fork's support
floor and intentional omissions.

## Install with Buildlib

Use [the fleet setup action](setup/README.md) with the project's
`tools.lock.json`. The archive installs both the CLI and the backend for
the exact fleet rustc. Linux releases use musl; upstream installer, Nix,
mise, and release workflows are not fleet entry points.

## Work on the fork

Use the qualified toolchain and environment for the lane you are changing.
Use plain Cargo for source tests; no additional task runner is required.

```sh
cargo test --workspace --locked
FORGE_EXPERIMENTAL_X86_NONE=1 cargo test --locked -p forge --test targets
```

On a musl host, build the shared plugin with
`RUSTFLAGS="-C target-feature=-crt-static"` and the CLI separately with the
default static linkage. The [Buildlib release recipe](scripts/release/buildlib.sh)
records the compiler identity and runs the no-LLVM-fallback smoke.
Compiler correctness and the [freestanding opt-in](docs/asterinas-freestanding.md)
have separate gates. [Refresh from upstream](.agents/skills/forge-rebase/SKILL.md)
without changing the fleet pin.

## Reference

- [CLI](docs/cli.md), [architecture](docs/architecture.md), and
  [engineering notes](docs/engineering-notes.md)
- [Benchmarks](docs/benchmarks.md) and [upstream rustc suite](docs/rustc-tests.md)
  for focused performance and compatibility investigations
- [Security and reporting](SECURITY.md)

Licensed under [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT).
