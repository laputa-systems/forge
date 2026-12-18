#!/bin/sh
# Fixture census over five arms (see docs/research/r2/receipt.md). usage: arms-census.sh OUTDIR
# i-cold: forge build, empty store. i-hit: forge build, fresh target, seeded store.
# ii-plugin: plain cargo, -Zcodegen-backend only. ii-plugin-lto: same plus FORGE_LTO=1.
# iii-llvm: plain cargo, LLVM. Same RUSTFLAGS mold link argument for the plain-cargo arms.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$1
. "$here/env.sh"
fx="$here/fixture"
tgt=x86_64-unknown-linux-musl
mold='-Clink-arg=-B/usr/local/libexec/mold'
cd "$fx"
rm -rf "$SCRATCH/t" "$FORGE_HOME" "$FORGE_STORE"
mkdir -p "$out" "$FORGE_HOME" "$FORGE_STORE"

forge_arm() { # forge_arm ARM TARGET_DIR
  RCW_LOG="$out/$1.rcw" CARGO_TARGET_DIR=$2 FORGE_RUSTC="$here/shim/rustc" FORGE_VERBOSE=1 \
    "$here/census.sh" "$1" "$out" "$2" "$FORGE_STORE" "$FORGE_HOME" -- \
    "$FORGE_BIN" build --release --target $tgt --no-llvm-fallback --no-host-macros
}
plain_arm() { # plain_arm ARM TARGET_DIR RUSTFLAGS [ENV=VAL]
  arm=$1 td=$2 rf=$3; shift 3
  rm -f "$out/$arm.rcw"
  env "$@" RCW_LOG="$out/$arm.rcw" RCW_MODE=wrapper RUSTC_WRAPPER="$here/shim/rustc" CARGO_BUILD_RUSTC_WRAPPER="$here/shim/rustc" \
    CARGO_TARGET_DIR=$td RUSTFLAGS="$rf" \
    "$here/census.sh" "$arm" "$out" "$td" -- "$CARGO" build --release --target $tgt --frozen
}
rm -f "$out"/i-*.rcw
forge_arm i-cold "$SCRATCH/t/c1"
forge_arm i-hit "$SCRATCH/t/c1h"
plain_arm ii-plugin "$SCRATCH/t/c2" "$mold -Zcodegen-backend=$PLUGIN" X=1
plain_arm ii-plugin-lto "$SCRATCH/t/c2l" "$mold -Zcodegen-backend=$PLUGIN" FORGE_LTO=1
plain_arm iii-llvm "$SCRATCH/t/c3" "$mold" X=1
