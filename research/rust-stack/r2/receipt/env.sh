# Sourced by the R2-A drivers. Required: SCRATCH (absolute, private), FORGE_ROOT (extracted release dir).
# Nothing here reads or prints secrets; the shared kache wrapper is disabled explicitly.
: "${SCRATCH:?}" "${FORGE_ROOT:?}"
export TMPDIR="$SCRATCH/tmp"
export RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER=
export RUSTUP_TOOLCHAIN=nightly-2026-11-09
export CARGO=/home/josh/.cargo/bin/cargo
export RCW_RUSTC=/home/josh/.cargo/bin/rustc
export FORGE_BIN="$FORGE_ROOT/bin/forge"
export PLUGIN="$FORGE_ROOT/lib/librustc_codegen_forge.so"
export FORGE_BACKEND="$PLUGIN"
export FORGE_HOME="$SCRATCH/fhome"
export FORGE_STORE="$SCRATCH/fstore"
export FORGE_OFFLINE=1
export CARGO_INCREMENTAL=0
mkdir -p "$TMPDIR" "$FORGE_HOME" "$FORGE_STORE"
