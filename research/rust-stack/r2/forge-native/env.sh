# Source from the kache export dir. Private, wrapper-free, pinned toolchain.
# usage: . env.sh WORKTREE ARM(llvm|forge)
WT=$1; ARM=$2
FD=/home/josh/repos/laputa-systems/forge/.work/wt/rust-stack-research/.work/tools/forge-f69f1891/forge-0.2.0.nightly20261109-x86_64-unknown-linux-musl
TC=$HOME/.rustup/toolchains/nightly-2026-11-09-x86_64-unknown-linux-musl
export TMPDIR=$WT/.work/tmp RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= CARGO_INCREMENTAL=0
export RUSTUP_TOOLCHAIN=nightly-2026-11-09
export CARGO_TARGET_DIR=$WT/.work/target-$ARM
export FORGE_HOME=$WT/.work/fhome FORGE_STORE=$WT/.work/fstore
export FORGE_RUSTC=$TC/bin/rustc FORGE_CARGO=$TC/bin/cargo FORGE_BACKEND=$FD/lib/librustc_codegen_forge.so
export FORGE_NO_LLVM_FALLBACK=1
T=x86_64-unknown-linux-musl
run_arm() { # extra cargo args after
  if [ "$ARM" = llvm ]; then
    $TC/bin/cargo test --frozen -p kache-protocol --lib --target $T -j2 "$@" -- --test-threads=1
  else
    $FD/bin/forge test --frozen --no-store --no-llvm-fallback --no-host-macros -p kache-protocol --lib --target $T -j2 "$@" -- --test-threads=1
  fi
}
# MATCH=1: give the LLVM arm Forge's default -Zthreads=4. RUSTFLAGS replaces the
# config's target rustflags, so the mold link arg is restated.
if [ "${MATCH:-}" = 1 ] && [ "$ARM" != forge ]; then
  export RUSTFLAGS="-Clink-arg=-B/usr/local/libexec/mold -Zthreads=4"
fi
if [ "${MATCH:-}" = 1 ] && [ "$ARM" = forge ]; then
  export FORGE_THREADS=4
fi
