# Asterinas freestanding build-std baseline

The fixture follows the default kernel ELF build at
[Asterinas 5c35fa56](https://github.com/laputa-systems/asterinas/tree/5c35fa56ec8e1427dbfcddb32c2acf0f07243fc5).
Cargo rebuilds the standard crates from rust-src. No historical guest,
captured rustc arguments or frontier diagnostics are required.

## Kernel inputs

| Source in Asterinas | Setting |
| --- | --- |
| `rust-toolchain.toml`, `osdk/src/arch.rs` | `nightly-2026-11-09`, `Arch::X86_64` selects `--target x86_64-unknown-none` |
| `osdk/src/commands/util.rs` | `-Zbuild-std=core,alloc,compiler_builtins -Zbuild-std-features=compiler-builtins-mem` |
| `osdk/src/cli.rs`, `osdk/src/config/scheme/action.rs` | OSDK appends environment RUSTFLAGS to the configured flags. The fixture assumes an empty input and coverage off. The root `OSDK.toml` supplies no extra kernel rustflags. The root `.cargo/config.toml` selects registries only. |
| `osdk/src/commands/build/mod.rs`, `build_kernel_elf` | `-C link-arg=-Tx86_64.ld -C relocation-model=static -C relro-level=off -C force-unwind-tables=yes --check-cfg cfg(ktest) -C no-redzone=y -C target-feature=+ermsb` |
| `osdk/src/base_crate/mod.rs` | The generated binary uses `osdk/src/base_crate/x86_64.ld.template` and copies the workspace profiles. The fixture extracts that linker script at the pin and defines its entry symbol. |
| `Makefile`, `osdk/src/config/scheme/action.rs`, root `Cargo.toml` | Default `RELEASE=0 RELEASE_LTO=0` selects dev, panic = unwind in the manifest, opt-level 0, debuginfo 2, no explicit CGU count or LTO. RELEASE=1 selects release with thin LTO and unwind. RELEASE_LTO=1 selects release-lto with full LTO, abort and one CGU. Only dev is exercised here. |

Check the target defaults with
`rustc +nightly-2026-11-09 -Zunstable-options --print target-spec-json --target x86_64-unknown-none`.
The code model is kernel, the ABI is softfloat and the features are
`-mmx,-sse,-sse2,-sse3,-ssse3,-sse4.1,-sse4.2,-avx,-avx2,+soft-float`
before OSDK adds ermsb. The target defaults to panic abort. Cargo passed
no explicit `-C panic` in the observed dev invocations. Unwind tables
are forced for backtraces. The PIE and +crt-static flags in
`osdk/src/commands/build/bin.rs` apply to linux-bzimage-setup separately.

## Replay on x86-64 Linux musl

Install the pinned toolchain with rustc-dev, rust-src and llvm-tools-preview.
Set ASTERINAS to a Git checkout containing the commit if it is outside
`$HOME/repos/laputa-systems/asterinas`. Run from the Forge root.

```sh
export TMPDIR="$PWD/.work/tmp"
mkdir -p "$TMPDIR"
export PLUGIN="$TMPDIR/backend09/debug/librustc_codegen_forge.so"
CARGO_TARGET_DIR="$TMPDIR/backend09" CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=0 RUSTC_WRAPPER=kache \
  RUSTFLAGS='-Ctarget-feature=-crt-static -Clink-arg=-fuse-ld=mold' \
  cargo +nightly-2026-11-09 build --locked --offline -p rustc_codegen_forge
tests/run_x86_none_build_std.sh
```

Each run prints its fresh working directory. Inspect `llvm.log`, `forge.log`
and `units` there. Host build scripts use rustc's default backend. The
Forge wrapper checks target invocations before executing rustc directly
with the plugin, clears the LLVM selector and requires all four target
crates for success. The allocator always fails. This is a cross-link test,
with no kernel boot or runtime claim.

## Results

At Forge `65d2d136` (plugin SHA-256
`a259c1a5e607b6de781b69ccf49ad61185492bfc961778a66dd688fac8159968`),
LLVM linked. Running `nm llvm/x86_64-unknown-none/debug/none-builtins`
showed `__udivti3`, `__floatuntidf`, `__divdf3` and `__multf3`.
Forge reached compiler_builtins 0.1.160 and refused libm's
`acos::r` in CGU 0 with “recursive freestanding soft-float lowering to
__muldf3 is forbidden while building compiler-builtins”. The fixture
itself had not reached Forge code generation.

1. With whole-crate helper resolution, the same call fails the ABI check.
   Both carrier signatures are `(i64, i64) -> i64`, but Forge recorded
   `nounwind=false` for the definition. The helper graph rejects it.
2. Preserving rustc's unwind fact for local definitions gets past that
   check. The next failure is in libm's `Float::roundeven` with
   “unsupported freestanding soft-float operation nearest”.
