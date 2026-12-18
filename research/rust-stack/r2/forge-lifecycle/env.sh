# Sourced by lifecycle.sh / seed.sh. usage: . env.sh WT ARM(FP|FS|FSI|FW|L)
# Private, wrapper-free, pinned toolchain. Nothing here prints secrets.
WT=$1; ARM=$2
FD=/home/josh/repos/laputa-systems/forge/.work/wt/rust-stack-research/.work/tools/forge-f69f1891/forge-0.2.0.nightly20261109-x86_64-unknown-linux-musl
TC=$HOME/.rustup/toolchains/nightly-2026-11-09-x86_64-unknown-linux-musl
T=x86_64-unknown-linux-musl
export TMPDIR=$WT/.work/tmp RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER=
export RUSTUP_TOOLCHAIN=nightly-2026-11-09
# Cargo's default incremental behaviour is the thing under test: do not set CARGO_INCREMENTAL.
unset CARGO_INCREMENTAL CARGO_BUILD_INCREMENTAL CARGO_TARGET_DIR FORGE_STORE_INCREMENTAL FORGE_VERBOSE
export FORGE_HOME=$WT/.work/fhome
export FORGE_RUSTC=$TC/bin/rustc FORGE_CARGO=$TC/bin/cargo FORGE_BACKEND=$FD/lib/librustc_codegen_forge.so
export FORGE_NO_LLVM_FALLBACK=1 FORGE_OFFLINE=1
case $ARM in
  FS)  export FORGE_STORE=$WT/.work/store-fs ;;
  FSI) export FORGE_STORE=$WT/.work/store-fsi FORGE_STORE_INCREMENTAL=1 ;;
  *)   export FORGE_STORE=$WT/.work/store-unused ;; # FP/FW pass --no-store; L never reads it
esac
# The checked command. Run from the agent directory (target = ./target).
run_arm() {
  case $ARM in
    L)  $TC/bin/cargo test --frozen -p kache-protocol --lib --target $T -j2 -- --test-threads=1 ;;
    FP|FW) $FD/bin/forge test --frozen --no-store -p kache-protocol --lib --target $T -j2 -- --test-threads=1 ;;
    FS|FSI|SEED-FS|SEED-FSI) $FD/bin/forge test --frozen -p kache-protocol --lib --target $T -j2 -- --test-threads=1 ;;
  esac
}
