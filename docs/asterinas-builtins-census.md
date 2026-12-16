# Asterinas compiler-builtins census

No new 16-unit census is qualified. Keep the results at Forge
`0feb2d653ea9dd4a120f48ec6eecec519dd8ea10` as historical evidence.

## Capture boundary

At [Asterinas 250b2cae](https://github.com/laputa-systems/asterinas/tree/250b2cae43977836faf2e4cf83702f22e74787ca),
`docs/forge-pvh-native-pair-runner.md` identifies the narrow division
fixture by the SHA-256 of its NUL-separated rustc arguments,
`f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c`.
It refers to the paired witness for capture instructions. That path runs
OSDK for x86_64-unknown-none with vmm-direct and pvh_boot.
`test/qualification/forge-osdk-source/verify.sh capture` requires
`d9ed689e39209f1c6d0731889295e0f33848e631339490673fb762ca1a5996c2`
for compiler_builtins. The wrapper saves argv, cwd and OUT_DIR.
The review supplies neither a separate generation command for the narrow
vector nor the environment selection for that capture. The paired hash
cannot validate a narrow capture.

The guest source is pinned but unavailable from the tested remote. Check
availability from an Asterinas scratch clone with the following commands.

```sh
git fetch --no-tags --depth=1 git@github.com:laputa-systems/asterinas.git 0fb0860c0af7433a74af51f55e46dd0c69907b49
git rev-parse '0fb0860c0af7433a74af51f55e46dd0c69907b49^{tree}'
```

The required tree is `790f2b1808d6ac8ae0535ff86cf3252ad40702dc`.
The review checkout itself has the expected OSDK lock file but the paired
runner checks the pristine guest commit independently. A reproducible new
capture needs accessible guest sources and an explicit narrow invocation
and environment contract. Compare two fresh captures before pinning any
new manifest.

## Backend requirement

The historical `run-native-frontier.sh` consumes ordered `CB_FRONTIER`
rows emitted inside `rustc_codegen_forge/src/driver.rs` and checks refusal
diagnostics from `src/lib.rs`. Neither the row producer nor the
`FORGE_AUDIT_PINNED_BUILTINS_NATIVE_FRONTIER` selector exists at
`86af30ed`. A shell-only port cannot collect those rows from that plugin.

## Build and check the plugin

From Forge `86af30ed28f5fece1231202aad1088087357c551` on native x86-64
Alpine Linux musl, use the installed Nov 9 nightly with rustc-dev,
rust-src, llvm-tools and the x86_64-unknown-none target. Override the
repository's Nov 13 default for both commands. Start with a fresh target
directory.

```sh
export TMPDIR="$PWD/.work/tmp" RUSTC_WRAPPER=kache
mkdir -p "$TMPDIR"
export CARGO_TARGET_DIR="$PWD/.work/tmp/backend09" CARGO_BUILD_JOBS=4
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
export RUSTFLAGS='-Ctarget-feature=-crt-static -Clink-arg=-fuse-ld=mold'
cargo +nightly-2026-11-09 build --locked --offline -p rustc_codegen_forge
export FORGE_TOOLCHAIN=nightly-2026-11-09 PLUGIN="$CARGO_TARGET_DIR/debug/librustc_codegen_forge.so"
sha256sum "$PLUGIN"
tests/run_x86_none.sh
```

Observed SHA-256 values for this build follow. The plugin digest identifies
one build. The smoke test checks default refusal, explicit Forge codegen
with fallback disabled and native execution against LLVM (19 equal lines).
It does not exercise the compiler-builtins archive.

| Input or output | SHA-256 |
| --- | --- |
| Cargo.lock | `b5ba9de9e5ba5af2ac7617e1892acaf886f754ac0cdb7c24e34dca1acc21d070` |
| cargo | `581047db3fcbc3729c5749c5862428518612ff10ee2198f4da105fd4163f6f55` |
| rustc at `5b7b37aefcb5b2fba3c2392bc9065b9e4602d494` | `5fcbc97a7f522e5fc88dfe5d9071139a13b1ac027b0d87cfe48dafd514660d31` |
| librustc_codegen_forge.so | `a259c1a5e607b6de781b69ccf49ad61185492bfc961778a66dd688fac8159968` |
