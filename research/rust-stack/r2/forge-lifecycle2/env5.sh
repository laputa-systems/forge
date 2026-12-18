# Experiment 5 variant of env.sh: adds arm FSW (store + seed) and PKGARGS (default: $PKGARGS).
# Sourced: . env5.sh WT ARM [STORE_DIR] ; ARM in FP FS FSI FW (Forge backend) | L
# Private, wrapper-free, pinned toolchain (same conventions as ../forge-lifecycle/env.sh).
# Optional: FHOME_DIR (default $WT/.work/fhome), EXTRA_RUSTFLAGS (appended to the mold link arg).
WT=$1; ARM=$2; STORE_DIR=${3:-}
FD=/home/josh/repos/laputa-systems/forge/.work/wt/rust-stack-research/.work/tools/forge-f69f1891/forge-0.2.0.nightly20261109-x86_64-unknown-linux-musl
TC=$HOME/.rustup/toolchains/nightly-2026-11-09-x86_64-unknown-linux-musl
T=x86_64-unknown-linux-musl
export TMPDIR=$WT/.work/tmp RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER=
export RUSTUP_TOOLCHAIN=nightly-2026-11-09
unset CARGO_INCREMENTAL CARGO_BUILD_INCREMENTAL CARGO_TARGET_DIR FORGE_STORE_INCREMENTAL FORGE_VERBOSE RUSTFLAGS
export FORGE_HOME=${FHOME_DIR:-$WT/.work/fhome}
export FORGE_RUSTC=$TC/bin/rustc FORGE_CARGO=$TC/bin/cargo FORGE_BACKEND=$FD/lib/librustc_codegen_forge.so
export FORGE_NO_LLVM_FALLBACK=1 FORGE_OFFLINE=1
if [ -n "${EXTRA_RUSTFLAGS:-}" ]; then export RUSTFLAGS="-Clink-arg=-B/usr/local/libexec/mold $EXTRA_RUSTFLAGS"; fi
export FORGE_STORE=${STORE_DIR:-$WT/.work/store-unused}
PKGARGS=${PKGARGS:--p kache-protocol --lib}
case $ARM in FSI) export FORGE_STORE_INCREMENTAL=1 ;; esac
# STRACE_OUT=file: trace execve (rustc command lines) of the whole process tree.
run_arm() {
  case ${STRACE_OUT:+S} in S) set -- strace -f -qq -e trace=execve -s 4000 -o "$STRACE_OUT" ;; *) set -- ;; esac
  case $ARM in
    L)  "$@" $TC/bin/cargo test --frozen $PKGARGS --target $T -j2 -- --test-threads=1 ;;
    FP|FW) "$@" $FD/bin/forge test --frozen --no-store $PKGARGS --target $T -j2 -- --test-threads=1 ;;
    FS|FSI|FSW) "$@" $FD/bin/forge test --frozen $PKGARGS --target $T -j2 -- --test-threads=1 ;;
  esac
}
