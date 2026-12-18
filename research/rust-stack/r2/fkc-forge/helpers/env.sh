# sourced; scratch env for FKC runs
: "${SCRATCH:?}" "${FORGE_ROOT:?}"
export TMPDIR=$SCRATCH/tmp RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER=
export RUSTUP_TOOLCHAIN=nightly-2026-11-09
export FORGE_STOCK=$FORGE_ROOT/bin/forge FORGE_NEW=$SCRATCH/target-forge/release/forge
PLUGIN=$FORGE_ROOT/lib/librustc_codegen_forge.so
export PLUGIN FORGE_BACKEND=$PLUGIN
export FORGE_HOME=$SCRATCH/fhome FORGE_OFFLINE=1 CARGO_INCREMENTAL=0
mkdir -p $TMPDIR $FORGE_HOME
tgt=x86_64-unknown-linux-musl
export BID=forge:blake3-bb5ae79807dc7f235284208222995e332b36c86ecdff00540367634e145bf27e
